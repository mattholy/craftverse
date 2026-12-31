import { test, expect } from '@playwright/test'
test.beforeEach(async ({ page }, info) => {
  const lines = []
  page.on('console', (msg) => lines.push(msg.type() + ' ' + msg.text()))
  page.on('pageerror', (err) => lines.push(String(err)))
  page.on('requestfailed', (req) => lines.push('FAILED ' + req.url()))
  page.on('response', (res) => lines.push(res.status() + ' ' + res.url()))
  info.annotations.push({ type: 'base', description: process.env.CV_BASE ?? '/' })
  logs.set(page, lines)
})
const logs = new WeakMap()
test.afterEach(async ({ page }, info) => {
  if (info.status !== info.expectedStatus)
    await info.attach('browser.log', { body: logs.get(page).join('\n'), contentType: 'text/plain' })
})

test('executes the Rust build probe in Chromium', async ({ page }) => {
  const wasm = page.waitForResponse((response) => response.url().endsWith('.wasm'))
  await page.goto('./#/diagnostics')
  expect((await wasm).ok()).toBe(true)
  await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
  await expect(page.getByTestId('probe')).toHaveText(
    (process.env.CV_VERSION ?? 'local-dev') + ' · Worker #1',
  )
})

test('resizes the backing buffer, opens the menu and survives a deep refresh', async ({ page }) => {
  const errors = []
  page.on('response', (response) => {
    if (response.status() >= 400) errors.push(response.url())
  })
  page.on('pageerror', (error) => errors.push(String(error)))
  await page.goto('./')
  const icon = await page.locator('link[rel=icon]').getAttribute('href')
  expect((await page.request.get(icon)).ok()).toBe(true)
  await page.setViewportSize({ width: 855, height: 503 })
  const cdp = await page.context().newCDPSession(page)
  for (const ratio of [1, 2]) {
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 855,
      height: 503,
      deviceScaleFactor: ratio,
      mobile: false,
    })
    await expect
      .poll(() => page.locator('canvas').evaluate((el) => [el.width, el.height, el.clientWidth]))
      .toEqual([855 * ratio, 503 * ratio, 855])
  }
  await page.getByText('选项…').click()
  await page.getByRole('button', { name: /环境检测/ }).click()
  await expect(page.getByTestId('probe')).toContainText('Worker #1')
  await page.reload()
  await expect(page.getByTestId('probe')).toContainText('Worker #1')
  await page.getByRole('button', { name: '返回' }).click()
  await expect(page.getByRole('dialog')).toHaveCount(0)
  expect(errors).toEqual([])
})

test('can retry a mismatched binding without reloading the document', async ({ page }) => {
  await page.route(
    '**/*.wasm',
    (route) =>
      route.fulfill({
        contentType: 'application/wasm',
        body: Buffer.from([0, 97, 115, 109, 1, 0, 0, 0]),
      }),
    { times: 1 },
  )
  await page.goto('./')
  await expect(page.locator('footer')).toContainText('ABI 不匹配')
  await page.getByText('重试').click()
  await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
})

for (const status of ['权限受限', '接口不可用', '未检测到设备']) {
  test('menu without optional APIs · ' + status, async ({ page }) => {
    await page.addInitScript((mode) => {
      Object.defineProperty(globalThis, 'Worker', { value: undefined })
      for (const api of ['gpu', 'storage'])
        Object.defineProperty(navigator, api, { value: undefined })
      Object.defineProperty(navigator, 'getGamepads', {
        value:
          mode === '接口不可用'
            ? undefined
            : () => {
                if (mode === '权限受限') throw new DOMException('Blocked', 'SecurityError')
                return []
              },
      })
    }, status)
    await page.goto('./#/diagnostics')
    await expect(page.getByTestId('probe')).toContainText('Worker 不可用')
    await expect(page.getByText(status, { exact: true })).toBeVisible()
  })
}

for (const [mode, transport, rtc] of [
  ['missing', '无接口', '无接口'],
  ['restricted', '访问受限', '访问受限'],
  ['incomplete', '缺少数据报', '缺少数据通道'],
  ['streams-missing', '缺少双向流', '接口已提供'],
  ['available', '接口已提供', '接口已提供'],
]) {
  test('passive multiplayer diagnostics · ' + mode, async ({ page }) => {
    await page.addInitScript((mode) => {
      globalThis.connectionAttempts = 0
      for (const name of ['WebTransport', 'RTCPeerConnection']) {
        class Probe {
          constructor() {
            globalThis.connectionAttempts++
          }
        }
        if (name === 'WebTransport') {
          if (mode !== 'streams-missing') Probe.prototype.createBidirectionalStream = () => {}
          if (mode !== 'incomplete') Probe.prototype.datagrams = {}
        } else if (mode !== 'incomplete') Probe.prototype.createDataChannel = () => {}
        Object.defineProperty(globalThis, name, {
          get() {
            if (mode === 'restricted') throw new DOMException('Blocked', 'SecurityError')
            return mode === 'missing' ? undefined : Probe
          },
        })
      }
    }, mode)
    await page.goto('./#/diagnostics')
    await expect(page.getByTestId('transport')).toHaveText(transport)
    await expect(page.getByTestId('rtc')).toHaveText(rtc)
    await expect(page.getByText(/尚未测试实际连接/)).toBeVisible()
    expect(await page.evaluate(() => globalThis.connectionAttempts)).toBe(0)
    await page.getByRole('button', { name: '返回' }).click()
    await expect(page.locator('dialog')).not.toBeVisible()
  })
}

for (const [locale, lang, ready] of [
  ['zh-CN', 'zh-CN', '已就绪'],
  ['en-GB', 'en-US', 'Ready'],
  ['fr-FR', 'zh-CN', '已就绪'],
]) {
  test.describe('interrupted boot · ' + locale, () => {
    test.use({ locale })
    test('restores one real echo worker after pagehide', async ({ page }) => {
      await page.addInitScript(() => {
        globalThis.echoAttempts = 0
        globalThis.Worker = class extends globalThis.Worker {
          postMessage(data, ...args) {
            if (typeof data === 'number' && ++globalThis.echoAttempts === 1) return
            super.postMessage(data, ...args)
          }
        }
      })
      await page.goto('./')
      await page.waitForFunction(() => globalThis.echoAttempts === 1)
      await page.evaluate(() => {
        globalThis.dispatchEvent(
          new globalThis.PageTransitionEvent('pagehide', { persisted: true }),
        )
        globalThis.dispatchEvent(
          new globalThis.PageTransitionEvent('pageshow', { persisted: true }),
        )
        globalThis.dispatchEvent(
          new globalThis.PageTransitionEvent('pageshow', { persisted: true }),
        )
      })
      await expect(page.locator('html')).toHaveAttribute('lang', lang)
      await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
      await expect(page.locator('footer')).toContainText(ready)
      expect(await page.evaluate(() => globalThis.echoAttempts)).toBe(2)
    })
  })
}
