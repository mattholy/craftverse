import { test, expect } from '@playwright/test'
test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })
for (const [locale, empty, retry] of [
  ['zh-CN', '还没有本地世界', '重新检测'],
  ['en-US', 'No local worlds', 'Check again'],
  ['fr-FR', '还没有本地世界', '重新检测'],
]) {
  test('empty list and GPU recovery ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    await page.addInitScript(() =>
      Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true }),
    )
    await page.goto('./')
    await expect(page.locator('.shelf')).toContainText(empty)
    const check = page.getByRole('button', { name: retry })
    await expect(check).toBeVisible()
    await page.evaluate(() => delete navigator.gpu)
    await check.click()
    await expect(page.locator('.shelf a')).toHaveCount(0)
    await page.close()
  })
}
test('storage denial has an independent retry', async ({ page }) => {
  await page.addInitScript(() =>
    Object.defineProperty(globalThis.indexedDB, 'open', { value: undefined, configurable: true }),
  )
  await page.goto('./')
  await expect(page.getByRole('button', { name: '重新读取' })).toBeVisible()
  await page.evaluate(() => delete globalThis.indexedDB.open)
  await page.getByRole('button', { name: '重新读取' }).click()
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
})
test('validates 64-bit seeds and never overwrites a normalized name', async ({ page }) => {
  await page.goto('./')
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill('West')
  await page.getByLabel('种子').fill('18446744073709551616')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('种子')
  await page.getByLabel('种子').fill('18446744073709551615')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByLabel('从夜晚开始').check()
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('li')).toContainText('生存')
  await page.reload()
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(' west ')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('同名')
  await page.getByText('取消').click()
  await expect(page.locator('li')).toContainText('18446744073709551615')
  const files = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    return Array.fromAsync(root.keys())
  })
  expect(files).toHaveLength(1)
})
test('cancel a stalled resource then open, exit and reject a missing manifest', async ({
  page,
}) => {
  await page.goto('./')
  await page.getByText('新建世界').click()
  await page.getByText('创建', { exact: true }).click()
  let pending
  await page.route(
    '**/gpu_bg*.wasm',
    (route) => {
      pending = route
    },
    { times: 1 },
  )
  const enter = page.getByRole('button', { name: '进入' })
  await enter.click()
  await expect(page.getByRole('status')).toContainText('加载渲染资源')
  await expect.poll(() => !!pending).toBe(true)
  await page.getByText('取消').click()
  await pending.abort()
  await enter.click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(enter).toBeEnabled()
  await expect(page.locator('canvas')).toHaveCount(1)
  await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    for await (const name of root.keys())
      if (name.startsWith('craftverse-')) await root.removeEntry(name)
  })
  await enter.click()
  await expect(page.getByRole('alert')).toContainText('无法打开世界')
  await page.keyboard.press('Escape')
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
  await expect(enter).toHaveCount(0)
})
test('persistent settings and controller-only creation, entry, pause and exit', async ({
  page,
}) => {
  await page.addInitScript(() => {
    globalThis.key = -1
    Object.defineProperty(navigator, 'getGamepads', {
      value: () =>
        globalThis.key === -2
          ? []
          : [
              {
                connected: true,
                index: 0,
                mapping: 'standard',
                axes: [globalThis.stick ?? 0, 0],
                buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === globalThis.key })),
              },
            ],
    })
  })
  const press = async (key) =>
    page.evaluate(async (k) => {
      const frame = () =>
        new Promise((resolve) =>
          globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(resolve)),
        )
      globalThis.key = k
      await frame()
      globalThis.key = -1
      await frame()
    }, key)
  await page.goto('./')
  await page.getByText('设置').click()
  await page.getByLabel('前进').selectOption('KeyI')
  await page.getByLabel('手柄确认键').selectOption('1')
  await page.getByLabel('摇杆死区').fill('30')
  await page.getByLabel('音量').fill('40')
  await page.getByLabel('灵敏度').fill('175')
  await page.getByText('保存').click()
  await page.reload()
  await page.getByText('设置').click()
  await expect(page.getByLabel('前进')).toHaveValue('KeyI')
  await expect(page.getByLabel('摇杆死区')).toHaveValue('30')
  await expect(page.getByLabel('音量')).toHaveValue('40')
  await expect(page.getByLabel('灵敏度')).toHaveValue('175')
  await press(0)
  await expect(page.locator('footer')).toContainText('B / ○ 确认')
  await press(1)
  await expect(page.getByLabel('世界名称')).toBeVisible()
  await press(1)
  const enter = page.getByRole('button', { name: '进入' })
  await expect(enter).toBeEnabled()
  await press(13)
  await press(12)
  await press(1)
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-stage', 'playing', { timeout: 12000 })
  await page.evaluate(() => {
    globalThis.stick = 1
  })
  await press(-1)
  await press(9)
  await expect(session).toHaveAttribute('data-paused', 'true')
  await press(9)
  await expect(session).toHaveAttribute('data-paused', 'false')
  await page.evaluate(() => {
    globalThis.stick = 0
    globalThis.key = -2
    globalThis.dispatchEvent(new Event('gamepaddisconnected'))
  })
  await expect(session).toHaveAttribute('data-paused', 'true')
  await page.evaluate(() => {
    globalThis.key = -1
    globalThis.dispatchEvent(new Event('gamepadconnected'))
  })
  await press(-1)
  await press(13)
  await press(13)
  await press(13)
  await press(1)
  await expect(enter).toBeVisible()
  await page.keyboard.press('Tab')
  await expect(page.locator('footer')).toContainText('Enter')
})
test('only the active screen offers the terrain fallback and closing restores the menu', async ({
  page,
}) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
  await page.goto('./')
  const fallback = page.locator('.shelf a')
  await expect(fallback).toBeVisible()
  await page.getByRole('button', { name: /环境检测/ }).click()
  await expect(fallback).toHaveCount(0)
  await expect(page.getByRole('link', { name: /地形实验室/ })).toHaveCount(1)
  await page.keyboard.press('Escape')
  await expect(fallback).toBeVisible()
  await fallback.click()
  await expect(page.getByTestId('terrain')).toBeVisible()
})
