import { test, expect } from '@playwright/test'
import { openPause, start, selectWorld } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
async function settings(page) {
  await page.getByRole('button', { name: '选项…', exact: true }).click()
}
async function done(page) {
  await page.getByRole('button', { name: '完成', exact: true }).click()
  await page.getByRole('button', { name: '完成', exact: true }).click()
  await expect(page.getByRole('button', { name: '单人游戏' })).toBeVisible()
}
async function exit(page) {
  await page.keyboard.press('Escape')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
}
async function enter(page) {
  await selectWorld(page)
  await page.getByRole('button', { name: '进入', exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
}
test('theme persists, stays out of host prompts and can be removed', async ({ page }) => {
  await page.goto('./')
  await settings(page)
  await page.getByText('界面与声音').click()
  const theme = page.getByLabel('游戏界面主题')
  await theme.selectOption('pine')
  await done(page)
  await start(page)
  await expect(page.locator('.hotbar')).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '6px')
  await expect(page.locator('.grid h3')).toHaveCSS('color', 'rgb(182, 251, 194)')
  await page.screenshot({ path: 'dist/ui/pine.png' })
  await page.keyboard.press('Escape')
  await expect(session).not.toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('--cv-surface', '')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  await page.getByText('界面与声音').click()
  await expect(theme).toHaveValue('pine')
  await theme.selectOption('default')
  await done(page)
  await enter(page)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '0px')
  await exit(page)
})

test('bundled SDK panels bind live slots, isolate protected screens and restore the official layout', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 940 })
  await start(page)
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  const welcome = page.locator('[data-panel="trail:panel:welcome"]')
  const trail = page.getByLabel(/行囊助手示例/)
  await expect(welcome).toHaveCount(0)
  await settings(page)
  await page.getByText('模组').click()
  await trail.check()
  await done(page)
  await expect(welcome).toHaveCount(0)
  await page.getByRole('button', { name: /角色管理/ }).click()
  await expect(welcome).toHaveCount(0)
  await page.reload()
  await enter(page)
  const meter = page.locator('[data-panel="trail:panel:meter"] progress')
  await expect(meter).toHaveAttribute('value', '19')
  await expect(meter).toHaveAccessibleName('背包占用')
  await page.screenshot({ path: 'dist/ui/hud.png' })
  await page.keyboard.press('F1')
  await expect(meter).toHaveCount(0)
  await page.keyboard.press('F1')
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(meter).toHaveCount(0)
  const pack = page.locator('.backpack')
  const columns = () =>
    pack
      .locator('.cells')
      .evaluate((el) => globalThis.getComputedStyle(el).gridTemplateColumns.split(' ').length)
  await expect(pack).toHaveAttribute('data-panel', 'trail:panel:pack')
  expect(await columns()).toBe(5)
  await pack.locator('.cell').first().press('Shift+Enter')
  const help = page.locator('[data-panel="trail:panel:help"]')
  await help.getByRole('button').click()
  await expect(help).toContainText('快捷移动')
  await page.screenshot({ path: 'dist/ui/trail.png' })
  for (const [tag, packName, tip] of [
    ['en-US', 'Trail pack', 'Quick move'],
    ['ja-JP', '旅行背包', '快捷移动'],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(pack).toHaveAccessibleName(packName)
    await expect(help).toContainText(tip)
  }
  await page.keyboard.press('Escape')
  await expect(meter).toHaveAttribute('value', '19')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  await page.getByText('模组').click()
  await trail.uncheck()
  await done(page)
  await expect(welcome).toHaveCount(0)
  await enter(page)
  await expect(meter).toHaveCount(0)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(pack).toHaveAttribute('data-panel', 'craftverse:panel:backpack')
  expect(await columns()).toBe(9)
  await expect(page.locator('.backpack .cell').nth(9)).toHaveAccessibleName(/云杉原木 × 12/)
  await expect(help).toHaveCount(0)
  await exit(page)
})

test('world content follows the selected local world and pause locks it to the active world', async ({
  page,
}) => {
  test.setTimeout(60000)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const trail = page.getByLabel(/行囊助手示例/)
  const meter = page.locator('[data-panel="trail:panel:meter"]')
  for (let i = 0; i < 2; i++) {
    await start(page)
    await openPause(page)
    await page.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(button('单人游戏')).toBeVisible()
  }
  await settings(page)
  await button('模组').click()
  const world = page.getByRole('combobox', { name: '选择世界' })
  await expect(world).toHaveValue('')
  await expect(trail).toHaveCount(0)
  await world.selectOption({ label: '新世界' })
  await trail.check()
  await world.selectOption({ label: '新世界-2' })
  await expect(trail).not.toBeChecked()
  const second = await world.inputValue()
  await button('完成').click()
  await button('材质包').click()
  await expect(world).toHaveValue(second)
  await expect(page.locator('.world-content')).toContainText('暂未开放')
  await done(page)
  await page.reload()
  await selectWorld(page, '新世界-2')
  await button('进入').click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await expect(meter).toHaveCount(0)
  await openPause(page)
  await button('设置').click()
  await button('模组').click()
  await expect(page.locator('.world-content')).toContainText('当前世界 · 新世界-2')
  await expect(world).toHaveCount(0)
  await expect(trail).not.toBeChecked()
  await trail.check()
  await button('完成').click()
  await button('完成').click()
  await button('继续').click()
  await expect(meter).toBeVisible()
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  await button('模组').click()
  await world.selectOption({ label: '新世界-2' })
  await expect(trail).toBeChecked()
  await trail.uncheck()
  await world.selectOption({ label: '新世界' })
  await expect(trail).toBeChecked()
})
