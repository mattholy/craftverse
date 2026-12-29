import { test, expect } from '@playwright/test'
for (const workers of [true, false]) {
  test('terrain section parity, workers=' + workers, async ({ page }) => {
    await page.addInitScript((enabled) => {
      Object.defineProperty(navigator, 'hardwareConcurrency', { value: 4 })
      if (!enabled) Object.defineProperty(globalThis, 'Worker', { value: undefined })
    }, workers)
    await page.goto('./#/diagnostics')
    await page.getByRole('link', { name: /地形实验室/ }).click()
    await page.getByRole('button', { name: '校验分段' }).click()
    await expect(page.getByRole('status')).toHaveText(
      (workers ? '3 Worker' : '单线程') + ' · 16,384 格一致',
    )
    await page.getByRole('button', { name: '返回' }).click()
    await expect(page.getByRole('dialog')).not.toBeVisible()
  })
}

test('cold four kilometre view shows the pinned mountain without near sections', async ({
  page,
}, info) => {
  await page.setViewportSize({ width: 1280, height: 850 })
  await page.goto('./#/terrain')
  const scene = page.getByTestId('terrain')
  await expect(scene).toHaveAttribute('data-ready', 'true', { timeout: 15000 })
  await expect(scene).toHaveAttribute('data-covered', String(257 * 257))
  await expect(scene).toHaveAttribute('data-peak', '1747')
  const stats = await scene.evaluate((e) => ({ ...e.dataset }))
  console.log('cold terrain', stats)
  expect(Number(stats.first)).toBeGreaterThan(0)
  expect(Number(stats.complete)).toBeGreaterThanOrEqual(Number(stats.first))
  const canvas = page.getByRole('dialog').locator('canvas')
  const bounds = await canvas.boundingBox()
  await canvas.hover({ position: { x: bounds.width * 0.4, y: bounds.height * 0.8 } })
  await expect(page.getByText(/X \d+ +Y \d+ +Z \d+/)).toBeVisible()
  await page.mouse.move(0, 0)
  await page.screenshot({ path: info.outputPath('ridge.png') })
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).not.toBeVisible()
})

test('closing mid-load and reopening does not accept an old preview', async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(globalThis, 'Worker', { value: undefined }))
  const errors = []
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto('./#/terrain')
  await expect(page.getByRole('status')).toHaveText('正在采样')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).not.toBeVisible()
  await page.goto('./#/terrain')
  const scene = page.getByTestId('terrain')
  await expect(scene).toHaveAttribute('data-ready', 'true', { timeout: 15000 })
  await expect(scene).toHaveAttribute('data-peak', '1747')
  expect(errors).toEqual([])
})
