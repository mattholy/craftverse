import { test, expect } from '@playwright/test'
import { simulateLock, openWorldList } from './play-helpers.js'
test.use({
  launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
  viewport: { width: 1366, height: 768 },
})
test('menu to world with keyboard, scaled controls, captions, pause and inventory', async ({
  page,
}) => {
  await simulateLock(page)
  await page.goto('./')
  await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
  await page.screenshot({ path: 'dist/ui/title.png' })
  await page.getByRole('button', { name: '选项…', exact: true }).press('Enter')
  await page.screenshot({ path: 'dist/ui/settings.png' })
  await page.getByText('辅助功能').press('Enter')
  await page.getByLabel('界面缩放').fill('125')
  await page.getByLabel('减少动态效果').check()
  await page.getByLabel('声音视觉提示').check()
  await page.getByText('完成').press('Enter')
  await page.getByText('界面与声音').press('Enter')
  await page.getByLabel('音量').fill('0')
  await page.getByText('完成').press('Enter')
  await page.getByText('键鼠与手柄').press('Enter')
  await page.getByLabel('打开物品栏').selectOption('KeyI')
  await page.getByRole('button', { name: '完成', exact: true }).press('Enter')
  await page.getByRole('button', { name: '完成', exact: true }).press('Enter')
  await page.getByText('单人游戏').press('Enter')
  await expect(page.getByText('新建世界')).toBeEnabled()
  await page.getByText('新建世界').press('Enter')
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).press('Enter')
  await expect(page.getByRole('button', { name: '进入' })).toBeEnabled({ timeout: 15000 })
  await page.getByRole('button', { name: '进入' }).press('Enter')
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await expect(page.locator('.caption')).toHaveText('风声')
  await expect(page.locator('.hotbar span').first()).toHaveCSS('width', '55px')
  await page.locator('canvas').click()
  await expect(page.locator('.stamina')).toHaveCount(0)
  await page.screenshot({ path: 'dist/ui/survival-hud.png' })
  await page.keyboard.press('i')
  await expect(page.locator('.hand')).toHaveCount(9)
  await expect(page.locator('.backpack .cell:not(.hand)')).toHaveCount(27)
  await expect(page.locator('.kiln,.chest')).toHaveCount(0)
  await page.screenshot({ path: 'dist/ui/bag.png' })
  await page.keyboard.press('i')
  await page.keyboard.press('Escape')
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'true')
  await page.screenshot({ path: 'dist/ui/pause.png' })
  await page.getByRole('button', { name: '设置', exact: true }).press('Enter')
  await page.getByRole('button', { name: '环境检测' }).click()
  await expect(page.getByTestId('probe')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(page.locator('.config')).toBeVisible()
  await page.keyboard.press('Escape')
  await expect(page.locator('.config')).toHaveCount(0)
  await page.getByRole('button', { name: /返回主菜单/ }).press('Enter')
  await expect(page.locator('.home')).toBeVisible()
})

test('presets only resize render buffers and F3 separates frames and callbacks', async ({
  page,
}) => {
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByText('创建', { exact: true }).click()
  await page.getByRole('button', { name: '进入' }).click()
  const el = page.locator('canvas')
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  const target = await el.getAttribute('data-target')
  for (const [quality, width] of [
    ['economy', 1025],
    ['fine', 1708],
    ['balanced', 1366],
  ]) {
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '设置' }).click()
    await page.getByText('视频设置').click()
    await page.getByLabel('渲染预设').selectOption(quality)
    const radius = { economy: '0', fine: '4096', balanced: '256' }[quality]
    await page.getByLabel('远景距离').selectOption(radius)
    await page.getByLabel('远景网格预算').selectOption(quality === 'fine' ? '64' : '768')
    await page.getByRole('button', { name: '完成', exact: true }).click()
    await page.getByRole('button', { name: '完成', exact: true }).click()
    await page.keyboard.press('Escape')
    await expect(el).toHaveAttribute('width', String(width))
    await expect(el).toHaveAttribute('data-horizon', new RegExp('^' + radius + ','))
    expect(await el.getAttribute('data-target')).toBe(target)
  }
  await page.keyboard.press('F3')
  await expect(page.locator('.stats')).toContainText('显示回调')
  await expect(page.locator('.stats')).toContainText('p99')
  await expect(page.locator('.stats')).toContainText('请求 256 / 实际 256', { timeout: 30000 })
  await page.keyboard.press('F3')
  await expect(page.locator('.stats')).toHaveCount(0)
})
