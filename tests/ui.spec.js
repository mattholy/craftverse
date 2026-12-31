import { test, expect } from '@playwright/test'
import { start } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
async function settings(page) {
  await page.getByRole('button', { name: '设置', exact: true }).click()
}
async function save(page) {
  await page.getByRole('button', { name: '保存', exact: true }).click()
  await expect(page.getByRole('button', { name: '新建世界' })).toBeVisible()
}
async function exit(page) {
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
}
async function enter(page) {
  await page.getByRole('button', { name: '进入', exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
}
test('theme persists, stays out of host prompts and can be removed', async ({ page }) => {
  await page.goto('./')
  await settings(page)
  const theme = page.getByLabel('游戏界面主题')
  await theme.selectOption('pine')
  await save(page)
  await start(page)
  await expect(page.locator('.hotbar')).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await page.keyboard.press('e')
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '6px')
  await expect(page.locator('.kiln h3')).toHaveCSS('color', 'rgb(182, 251, 194)')
  await page.screenshot({ path: 'dist/ui/pine.png' })
  await page.keyboard.press('Escape')
  await expect(session).not.toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('--cv-surface', '')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  await expect(theme).toHaveValue('pine')
  await theme.selectOption('default')
  await save(page)
  await enter(page)
  await page.keyboard.press('e')
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '0px')
  await exit(page)
})
