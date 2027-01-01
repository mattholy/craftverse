import { expect } from '@playwright/test'
export async function ensureCharacter(page, name = 'River') {
  await page.locator('.identity-link:enabled').waitFor()
  const login = page.getByRole('button', { name: /^(登录|Log in)$/ })
  if (await login.isVisible()) {
    await login.click()
    await page.getByRole('button', { name: /^(创建角色|Create character)$/ }).click()
    await page.getByLabel(/^(昵称|Nickname)$/).fill(name)
    await page.getByLabel(/^(本地口令|Local password)$/).fill('world fixture only')
    await page.getByLabel(/^(确认口令|Confirm password)$/).fill('world fixture only')
    await page.getByRole('button', { name: /^(保存|Save)$/ }).click()
    await expect(page.locator('.card[data-current=true]')).toContainText(name)
    await page.getByRole('button', { name: /^(返回|Back)$/ }).click()
  }
  await expect(page.getByRole('button', { name: /^(单人游戏|Single player)$/ })).toBeEnabled()
}
export async function openWorldList(page) {
  await ensureCharacter(page)
  await page.getByRole('button', { name: /^(单人游戏|Single player)$/ }).click()
}
export async function selectWorld(page, name) {
  await page.locator('.home, .browser-menu').waitFor()
  if (await page.locator('.home').isVisible()) await openWorldList(page)
  const rows = page.getByRole('listitem')
  await (name ? rows.filter({ has: page.getByText(name, { exact: true }) }) : rows)
    .getByRole('button')
    .click()
}
export async function start(page, seed = '42') {
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill(seed)
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  return page.locator('canvas')
}
// The macOS automation session can refuse lock even on a blank document.
export async function simulateLock(page) {
  await page.addInitScript(() => {
    const doc = globalThis.document
    function change(element) {
      Object.defineProperty(doc, 'pointerLockElement', { value: element, configurable: true })
      doc.dispatchEvent(new Event('pointerlockchange'))
    }
    globalThis.Element.prototype.requestPointerLock = async function () {
      change(this)
    }
    doc.exitPointerLock = () => change(null)
  })
}

export async function openPause(page) {
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-stage', /^(playing|failed)$/, { timeout: 15000 })
  if (!(await session.isVisible())) await page.keyboard.press('Escape')
  await expect(session).toBeVisible()
}

// Travel and rest are public host commands, with no controls in world settings.
// Observe the current host during the pause event. Restore its method before
// returning so the UI, checkpoint writer and renderer run unmodified.
export async function pauseHost(page) {
  const host = await page.evaluateHandle(async () => {
    const assets = performance.getEntriesByType('resource').map((r) => r.name)
    const gpu = await import(assets.find((url) => /\/gpu-[^/]+\.js$/.test(url)))
    const { Play } = Object.values(gpu).find((module) => module.Play)
    const original = Play.prototype.command
    let command
    try {
      Play.prototype.command = function (...args) {
        command = (action) => original.call(this, this.epoch(), JSON.stringify(action))
        return original.apply(this, args)
      }
      globalThis.dispatchEvent(new Event('cv-pause'))
    } finally {
      Play.prototype.command = original
    }
    if (!command) throw new Error('Expected a running world')
    return command
  })
  await expect(page.locator('.resume')).toBeVisible()
  return (action) =>
    host.evaluate((command, action) => {
      const result = command(action)
      return result === 'ok' ? result : JSON.parse(result)
    }, action)
}

export async function dualSense(page) {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'getGamepads', {
      value: () => [
        {
          connected: true,
          index: 0,
          id: 'DualSense Wireless Controller',
          mapping: 'standard',
          axes: [globalThis.padKey === 'left' ? -1 : 0, globalThis.padKey === 'up' ? -1 : 0, 0, 0],
          buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: globalThis.padKey === i })),
        },
      ],
    })
  })
  return (...keys) =>
    page.evaluate(async (keys) => {
      // Each transition has to be visible to at least one poll.
      const frame = () => new Promise((r) => globalThis.requestAnimationFrame(r))
      for (const key of keys) {
        globalThis.padKey = key
        await frame()
        globalThis.padKey = -1
        await frame()
      }
    }, keys)
}
