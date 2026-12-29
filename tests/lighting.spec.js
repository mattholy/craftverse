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

test('bloom affects the scene only and releases its target on disable and fallback', async ({
  page,
}) => {
  await page.addInitScript(() => {
    const request = globalThis.GPUAdapter.prototype.requestDevice
    globalThis.bloom = { count: 0, live: 0, reject: false, errors: 0 }
    globalThis.GPUAdapter.prototype.requestDevice = async function (...args) {
      const device = await request.apply(this, args)
      device.addEventListener('uncapturederror', () => globalThis.bloom.errors++)
      const create = device.createTexture.bind(device)
      device.createTexture = (desc) => {
        if (desc.label !== 'bloom input') return create(desc)
        const state = globalThis.bloom
        state.count++
        state.live++
        // Real bind group validation failure. The default surface stays usable.
        const texture = create(
          state.reject ? { ...desc, usage: globalThis.GPUTextureUsage.RENDER_ATTACHMENT } : desc,
        )
        const destroy = texture.destroy.bind(texture)
        texture.destroy = () => {
          state.live--
          destroy()
        }
        return texture
      }
      return device
    }
  })
  const canvas = await openLab(page)
  const status = page.getByRole('dialog').getByRole('status')
  const select = page.getByLabel('后处理')
  const hud = page.getByTestId('hud')
  await page.getByLabel('时刻').fill('0')
  await expect(hud).toContainText('00:00')
  const initial = await canvas.screenshot()
  const originalHud = await hud.screenshot()
  const stats = () => page.evaluate(() => globalThis.bloom)
  expect((await stats()).count).toBe(0)
  for (const [mode, message] of [
    ['off', '已呈现'],
    ['invalid', '非法效果图'],
    ['over', '超出后处理预算'],
    ['bloom', '辉光初始化失败'],
  ]) {
    await select.selectOption('bloom')
    await expect(status).toHaveText('已呈现 · 辉光')
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(false)
    expect((await hud.screenshot()).equals(originalHud)).toBe(true)
    expect((await stats()).live).toBe(1)
    if (mode === 'off') await canvas.screenshot({ path: dir + '/bloom.png' })
    if (mode === 'bloom') {
      await select.selectOption('off')
      await page.evaluate(() => {
        globalThis.bloom.reject = true
      })
    }
    const count = (await stats()).count
    await select.selectOption(mode)
    await expect(status).toContainText(message)
    if (mode !== 'off') await expect(status).toContainText('已恢复默认管线')
    await expect(select).toHaveValue('off')
    await expect.poll(async () => (await canvas.screenshot()).equals(initial)).toBe(true)
    expect(await stats()).toMatchObject({
      count: count + Number(mode === 'bloom'),
      live: 0,
      errors: 0,
    })
  }
})
