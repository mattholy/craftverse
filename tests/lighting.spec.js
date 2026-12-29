import { test, expect } from '@playwright/test'

const hardware = process.env.CV_EDGE === '1' || process.env.CV_CHROME === '1'
test.use({
  launchOptions: hardware
    ? {
        channel: process.env.CV_EDGE === '1' ? 'msedge' : 'chromium',
        args: ['--use-angle=metal', '--enable-gpu'],
      }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})

const dir = 'dist/lighting/' + (hardware ? 'metal' : 'swiftshader')
async function openLab(page) {
  await page.goto('./#/lighting')
  await expect(page.getByRole('dialog').getByRole('status')).toHaveText('已呈现', {
    timeout: 20000,
  })
  return page.getByRole('dialog').locator('canvas')
}

test('fixed garden view reproduces daylight, moonlight and corner shading', async ({ page }) => {
  const canvas = await openLab(page)
  const noon = await canvas.screenshot({ path: dir + '/noon.png' })
  const box = await canvas.boundingBox()
  const path = () =>
    page.screenshot({
      clip: {
        x: box.x + box.width * 0.46,
        y: box.y + box.height * 0.5,
        width: box.width * 0.06,
        height: box.height * 0.1,
      },
    })
  const litPath = await path()
  const ao = page.getByLabel('环境遮蔽')
  await ao.uncheck()
  await expect.poll(async () => (await canvas.screenshot()).equals(noon)).toBe(false)
  await canvas.screenshot({ path: dir + '/no-ao.png' })
  await ao.check()
  await expect.poll(async () => (await canvas.screenshot()).equals(noon)).toBe(true)
  await page.getByLabel('时刻').fill('0')
  await expect(page.getByTestId('hud')).toContainText('00:00')
  await expect.poll(async () => (await path()).equals(litPath)).toBe(false)
  const night = await canvas.screenshot({ path: dir + '/night.png' })
  expect(night.equals(noon)).toBe(false)
  await page.getByLabel('昼夜').uncheck()
  await expect.poll(async () => (await canvas.screenshot()).equals(noon)).toBe(true)
  await page.getByLabel('昼夜').check()
  await page.getByLabel('视角').fill('195')
  await expect(page.getByTestId('hud')).toContainText('195°')
  await page.getByLabel('视角').fill('28')
  await expect.poll(async () => (await canvas.screenshot()).equals(night)).toBe(true)
})
