import { test, expect } from '@playwright/test'
import { start, simulateLock } from './play-helpers.js'
test.use({
  viewport: { width: 1920, height: 1080 },
  deviceScaleFactor: 1,
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE
      ? ['--use-angle=metal', '--enable-gpu']
      : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
test('cold summit view covers the unvisited snow peak 32.298 km away', async ({ page }) => {
  test.setTimeout(90000)
  await simulateLock(page)
  await page.addInitScript(() =>
    globalThis.localStorage.setItem('craftverse.settings.1', JSON.stringify({ distance: 2048 })),
  )
  const canvas = await start(page, true)
  const begin = Date.now()
  await canvas.click()
  await page.keyboard.press('F1')
  await page.evaluate(() =>
    globalThis.dispatchEvent(
      new globalThis.MouseEvent('mousemove', { movementX: 131, movementY: -192 }),
    ),
  )
  await expect(canvas).toHaveAttribute('data-horizon', /^2048,2048,\d+,\d+,0,4,100,/, {
    timeout: 60000,
  })
  const elapsed = Date.now() - begin
  const state = await canvas.evaluate((el) => ({ ...el.dataset }))
  console.log({ elapsed, state })
  expect(elapsed).toBeLessThan(60000)
  const [x, y, z] = state.eye.split(',').map(Number)
  expect(Math.hypot(15715 - x, 5389 - z)).toBeCloseTo(32298, 0)
  expect(y).toBeGreaterThan(1895)
  const [yaw, pitch] = state.view.split(',').map(Number)
  expect(yaw).toBeCloseTo(0.3285, 2)
  expect(pitch).toBeCloseTo(0, 2)
  await page.screenshot({ path: 'dist/play/peak32.png' })
})
