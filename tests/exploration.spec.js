import { expect, test } from '@playwright/test'
import { start } from './play-helpers.js'
test.use({
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge' }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})
test('pins and explored chunks persist across reload', async ({ page }) => {
  const canvas = await start(page)
  const open = async () => {
    await page.keyboard.press('e')
    await page.getByRole('button', { name: '探索地图' }).click()
    await expect(page.locator('.tiles span')).toHaveCount(121)
  }
  await open()
  const pin = page.locator('.pin')
  await pin.click()
  const point = await page.locator('.atlas li').textContent()
  await page.keyboard.press('Escape')
  await page.keyboard.press('f')
  await page.keyboard.down('w')
  await expect
    .poll(async () => Number((await canvas.getAttribute('data-eye')).split(',')[0]), {
      timeout: 12000,
    })
    .toBeGreaterThan(-2029)
  await page.keyboard.up('w')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await open()
  await expect(page.locator('.atlas li')).toHaveText(point)
  await expect(page.locator('.marked:not(.here)')).toHaveCount(1)
  await expect(page.locator('.atlas')).not.toContainText('已探索 1 个区块')
})
