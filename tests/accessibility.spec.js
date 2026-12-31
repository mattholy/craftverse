import { test, expect } from '@playwright/test'
import { simulateLock } from './play-helpers.js'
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
  await page.getByRole('button', { name: '设置', exact: true }).press('Enter')
  await page.screenshot({ path: 'dist/ui/settings.png' })
  await page.getByLabel('界面缩放').fill('125')
  await page.getByLabel('减少动态效果').check()
  await page.getByLabel('声音视觉提示').check()
  await page.getByLabel('音量').fill('0')
  await page.getByLabel('打开物品栏').selectOption('KeyI')
  await page.getByRole('button', { name: '保存', exact: true }).press('Enter')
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
  await page.screenshot({ path: 'dist/ui/survival-hud.png' })
  await page.keyboard.press('i')
  await expect(page.locator('.hand')).toHaveCount(9)
  await page.screenshot({ path: 'dist/ui/bag.png' })
  await page.keyboard.press('i')
  await page.keyboard.press('Escape')
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'true')
  await page.screenshot({ path: 'dist/ui/pause.png' })
  await page.getByRole('button', { name: '设置', exact: true }).press('Enter')
  await page.getByLabel('前进').press('Escape')
  await expect(page.locator('.config')).toHaveCount(0)
  await page.getByRole('button', { name: /返回主菜单/ }).press('Enter')
  await expect(page.locator('.home')).toBeVisible()
})
