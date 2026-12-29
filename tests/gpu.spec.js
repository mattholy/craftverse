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

test('depth is independent of block submission order', async ({ page }) => {
  await page.goto('./#/gpu')
  await expect(page.getByRole('status')).toContainText('已呈现')
  const canvas = page.getByRole('dialog').locator('canvas')
  const original = await canvas.screenshot()
  await page.evaluate(() => {
    const proto = globalThis.GPURenderPassEncoder.prototype
    const draw = proto.draw
    proto.draw = function (vertices, instances, ...rest) {
      if (instances > 1) {
        for (let i = instances - 1; i >= 0; i--) draw.call(this, vertices, 1, 0, i)
        globalThis.reversed = instances
      } else draw.call(this, vertices, instances, ...rest)
    }
  })
  const angle = page.getByRole('slider')
  await angle.press('ArrowRight')
  await page.waitForFunction(() => globalThis.reversed > 100)
  await angle.press('ArrowLeft')
  await angle.blur()
  await expect.poll(async () => (await canvas.screenshot()).equals(original)).toBe(true)
})

test('DPR, zero size and fullscreen restore the drawing buffer', async ({ page }) => {
  await page.goto('./#/gpu')
  const canvas = page.getByRole('dialog').locator('canvas')
  const size = () => canvas.evaluate((el) => [el.width, el.height, el.clientWidth, el.clientHeight])
  await expect(page.getByRole('status')).toContainText('已呈现')
  const cdp = await page.context().newCDPSession(page)
  for (const ratio of [2, 1]) {
    await cdp.send('Emulation.setDeviceMetricsOverride', {
      width: 900,
      height: 700,
      deviceScaleFactor: ratio,
      mobile: false,
    })
    await expect
      .poll(async () => {
        const [w, h, cw, ch] = await size()
        return [w / cw, h / ch]
      })
      .toEqual([ratio, ratio])
  }
  await canvas.evaluate((el) => {
    el.style.height = '0'
  })
  await expect(page.getByRole('status')).toContainText('正在准备')
  await canvas.evaluate((el) => {
    el.style.height = ''
  })
  await expect(page.getByRole('status')).toContainText('已呈现')
  const before = await size()
  await page.getByRole('button', { name: '全屏' }).click()
  await expect.poll(size).toEqual([900, 700, 900, 700])
  await page.getByRole('button', { name: '退出全屏' }).click()
  await expect.poll(size).toEqual(before)
})

test('frame dependencies and GPU resources follow scene lifetime', async ({ page }) => {
  await page.addInitScript(() => {
    const live = (globalThis.live = { devices: 0, buffers: 0, textures: 0 })
    function track(resource, key) {
      live[key]++
      const destroy = resource.destroy.bind(resource)
      resource.destroy = () => {
        live[key]--
        destroy()
      }
      return resource
    }
    const proto = globalThis.GPUAdapter.prototype
    const request = proto.requestDevice
    proto.requestDevice = async function (...args) {
      const device = track(await request.apply(this, args), 'devices')
      for (const [method, key] of [
        ['createBuffer', 'buffers'],
        ['createTexture', 'textures'],
      ]) {
        const create = device[method].bind(device)
        device[method] = (...args) => track(create(...args), key)
      }
      return device
    }
  })
  const counts = () => page.evaluate(() => globalThis.live)
  await page.goto('./')
  for (let i = 0; i < 5; i++) {
    await page.goto('./#/gpu')
    await expect(page.getByRole('status')).toContainText('已呈现')
    await page.locator('summary').click()
    await expect(page.locator('pre')).toContainText(
      /Sky.*surface → sky.*Opaque.*sky \+ camera \+ blocks → color \+ depth.*Present.*color → display/s,
    )
    expect(await counts()).toEqual({ devices: 1, buffers: 2, textures: 1 })
    await page.getByRole('button', { name: '返回' }).click()
    await expect.poll(counts).toEqual({ devices: 0, buffers: 0, textures: 0 })
  }
})

test('device loss preserves edited world through a failed retry', async ({ page }) => {
  await page.addInitScript(() => {
    const proto = globalThis.GPUAdapter.prototype
    const request = proto.requestDevice
    let attempts = 0
    proto.requestDevice = async function (...args) {
      if (++attempts === 2) throw new Error('device offline')
      return (globalThis.device = await request.apply(this, args))
    }
  })
  await page.goto('./#/gpu')
  const canvas = page.getByRole('dialog').locator('canvas')
  const slider = page.getByRole('slider')
  await expect(page.getByRole('status')).toContainText('已呈现')
  await slider.press('ArrowRight')
  await slider.blur()
  const first = await canvas.screenshot()
  await page.getByRole('button', { name: '熄灯' }).click()
  await expect.poll(async () => !(await canvas.screenshot()).equals(first)).toBe(true)
  const dark = await canvas.screenshot()
  await page.evaluate(() => globalThis.device.destroy())
  await expect(page.getByRole('alert')).toContainText('设备已丢失')
  const retry = page.getByRole('button', { name: '重新连接' })
  await retry.click()
  await expect(page.getByRole('alert')).toContainText('无法创建设备')
  await retry.click()
  await expect(page.getByRole('status')).toContainText('已呈现')
  await expect(slider).toHaveValue('33')
  await expect.poll(async () => (await canvas.screenshot()).equals(dark)).toBe(true)
  await page.getByRole('button', { name: '点灯' }).click()
  await expect.poll(async () => (await canvas.screenshot()).equals(first)).toBe(true)
})
