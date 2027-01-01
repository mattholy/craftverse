import { test, expect } from '@playwright/test'
import { simulateLock, openWorldList, ensureCharacter } from './play-helpers.js'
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
  await ensureCharacter(page)
  await page.getByText('单人游戏').press('Enter')
  await expect(page.getByText('新建世界')).toBeEnabled()
  await page.getByText('新建世界').press('Enter')
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).press('Enter')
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

test('custom video settings survive reload and switching presets', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'languages', { value: ['en-US'] })
  })
  async function openVideo() {
    await page.getByText('Options…', { exact: true }).click()
    await page.getByText('Video settings', { exact: true }).click()
  }
  await page.goto('./')
  await openVideo()
  const custom = page.getByRole('button', { name: 'Custom', exact: true })
  const distance = page.getByLabel('Distant terrain')
  const budget = page.getByLabel('Distant mesh budget')
  const cap = page.getByLabel('Resolution cap')
  await distance.selectOption('128')
  await expect(custom).toHaveAttribute('aria-pressed', 'true')
  await budget.selectOption('16384')
  await cap.selectOption('2160')
  await page.getByRole('button', { name: 'Low', exact: true }).click()
  await page.reload()
  await openVideo()
  await expect(cap).toHaveValue('1080')
  await custom.click()
  await expect(distance).toHaveValue('128')
  await expect(budget).toHaveValue('16384')
  await expect(cap).toHaveValue('2160')
  await page.screenshot({ path: 'dist/ui/video-custom-en.png' })
})

test('presets update distant terrain without changing the target, and F3 reports native pixels', async ({
  page,
}) => {
  test.setTimeout(60000)
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByText('创建', { exact: true }).click()
  const el = page.locator('canvas')
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  const target = await el.getAttribute('data-target')
  for (const [quality, radius, budget] of [
    ['economy', 64, 16384],
    ['fine', 512, 65536],
    ['cine', 2048, 131072],
    ['balanced', 256, 32768],
  ]) {
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '设置' }).click()
    await page.getByText('视频设置').click()
    const button = page.locator(`button[data-quality="${quality}"]`)
    await button.press('Enter')
    await expect(button).toHaveAttribute('aria-pressed', 'true')
    await expect(page.getByLabel('远景距离')).toHaveValue(String(radius))
    await expect(page.getByLabel('远景网格预算')).toHaveValue(String(budget))
    if (quality === 'economy') {
      await page.setViewportSize({ width: 2048, height: 1152 })
      await expect(el).toHaveAttribute('width', '1920')
      await expect(el).toHaveAttribute('height', '1080')
      await page.setViewportSize({ width: 1366, height: 768 })
    }
    if (quality === 'cine') {
      await expect(page.locator('[data-quality]')).toHaveText(['低', '中', '高', 'Cine', '自定义'])
      await page.screenshot({ path: 'dist/ui/video.png' })
      const custom = page.getByRole('button', { name: '自定义', exact: true })
      const cap = page.getByLabel('渲染分辨率上限')
      await custom.click()
      await expect(cap).toHaveValue('2160')
      await cap.selectOption('720')
      await expect(el).toHaveAttribute('width', '1280')
      await expect(el).toHaveAttribute('height', '720')
      await page.getByLabel('远景距离').selectOption('512')
      await page.getByLabel('远景网格预算').selectOption('32768')
      await expect(el).toHaveAttribute('data-horizon', /^512,\d+,33554432,/)
      await page.screenshot({ path: 'dist/ui/video-custom.png' })
      await button.click()
      await expect(el).toHaveAttribute('width', '1366')
      await custom.click()
      await expect(el).toHaveAttribute('width', '1280')
      await expect(el).toHaveAttribute('data-horizon', /^512,\d+,33554432,/)
      await button.click()
      await page.getByLabel('远景距离').selectOption('4096')
      await page.getByLabel('远景网格预算').selectOption('64')
      await expect(el).toHaveAttribute('data-horizon', /^4096,\d+,65536,/)
      await expect(button).toHaveAttribute('aria-pressed', 'false')
      await expect(custom).toHaveAttribute('aria-pressed', 'true')
      await expect(cap).toHaveValue('2160')
      await button.click()
    }
    await page.getByRole('button', { name: '完成', exact: true }).click()
    await page.getByRole('button', { name: '完成', exact: true }).click()
    await page.keyboard.press('Escape')
    await expect(el).toHaveAttribute('width', '1366')
    await expect(el).toHaveAttribute(
      'data-horizon',
      new RegExp(`^${radius},[0-9]+,${budget * 1024},`),
    )
    expect(await el.getAttribute('data-target')).toBe(target)
  }
  await page.keyboard.press('F3')
  await expect(page.locator('.stats')).toContainText('渲染分辨率 1366 × 768')
  await expect(page.locator('.stats')).toContainText('显示回调')
  await expect(page.locator('.stats')).toContainText('p99')
  await expect(page.locator('.stats')).toContainText('请求 256 / 实际 256', { timeout: 30000 })
  await page.keyboard.press('F3')
  await expect(page.locator('.stats')).toHaveCount(0)
})
