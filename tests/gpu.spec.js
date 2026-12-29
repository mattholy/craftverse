import { test, expect } from '@playwright/test'

test.use({
  launchOptions:
    process.env.CV_EDGE === '1'
      ? { channel: 'msedge', args: ['--use-angle=metal', '--enable-gpu'] }
      : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})

test('renders Rust geometry on a WebGPU surface', async ({ page }, info) => {
  page.on('console', (msg) => {
    if (msg.type() === 'error') console.error(msg.text())
  })
  page.on('pageerror', (e) => console.error(e.message))
  await page.goto('./#/diagnostics')
  await page.getByRole('link', { name: /渲染实验室/ }).click()
  await expect(page.getByRole('status')).toContainText('已呈现', { timeout: 12000 })
  const image = await page
    .getByRole('dialog')
    .locator('canvas')
    .screenshot({ path: info.outputPath('scene.png') })
  const colors = await page.evaluate(async (base64) => {
    const bitmap = await globalThis.createImageBitmap(
      await (await fetch('data:image/png;base64,' + base64)).blob(),
    )
    const ctx = new globalThis.OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
    ctx.drawImage(bitmap, 0, 0)
    const pixel = (x, y) => Array.from(ctx.getImageData(x, y, 1, 1).data)
    return [pixel(2, 2), pixel(bitmap.width / 2, bitmap.height / 2)]
  }, image.toString('base64'))
  expect(colors[1]).not.toEqual(colors[0])
})

for (const api of ['missing', 'adapter', 'device']) {
  test('GPU failure can exit: ' + api, async ({ page }) => {
    await page.addInitScript((api) => {
      if (api === 'missing')
        Object.defineProperty(globalThis.navigator, 'gpu', { value: undefined })
      if (api === 'adapter') globalThis.navigator.gpu.requestAdapter = async () => null
      if (api === 'device')
        globalThis.GPUAdapter.prototype.requestDevice = async () => {
          throw new Error('unavailable')
        }
    }, api)
    await page.goto('./#/gpu')
    await expect(page.getByRole('alert')).toContainText(
      { missing: '未提供 WebGPU', adapter: '适配器', device: '无法创建设备' }[api],
    )
    await page.getByRole('button', { name: '返回' }).click()
    await expect(page.getByRole('dialog')).not.toBeVisible()
  })
}
