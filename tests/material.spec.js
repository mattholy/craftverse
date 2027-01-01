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

/** Screenshot the canvas and report per-band pixel counts in a region. */
async function bands(page, region) {
  const canvas = page.getByRole('dialog').locator('canvas')
  const shot = await canvas.screenshot()
  return page.evaluate(
    async ({ base64, x0, x1, y0, y1 }) => {
      const bitmap = await globalThis.createImageBitmap(
        await (await fetch('data:image/png;base64,' + base64)).blob(),
      )
      const ctx = new globalThis.OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
      ctx.drawImage(bitmap, 0, 0)
      const w = bitmap.width
      const h = bitmap.height
      const counts = { magenta: 0, black: 0, white: 0, sky: 0, other: 0 }
      const unexpected = new Map()
      const px = (x, y) => Array.from(ctx.getImageData(x, y, 1, 1).data)
      for (let y = Math.floor(y0 * h); y < Math.ceil(y1 * h); y += 2) {
        for (let x = Math.floor(x0 * w); x < Math.ceil(x1 * w); x += 2) {
          const [r, g, b] = px(x, y)
          if (r > 215 && g < 40 && b > 215) counts.magenta++
          else if (r < 40 && g < 40 && b < 40) counts.black++
          else if (r > 215 && g > 215 && b > 215) counts.white++
          else if (Math.abs(r - 32) < 40 && Math.abs(g - 48) < 40 && Math.abs(b - 72) < 40)
            counts.sky++
          else {
            counts.other++
            const key = r + ',' + g + ',' + b
            unexpected.set(key, (unexpected.get(key) ?? 0) + 1)
          }
        }
      }
      return {
        counts,
        unexpected: [...unexpected.entries()].sort((a, b) => b[1] - a[1]).slice(0, 6),
      }
    },
    { base64: shot.toString('base64'), ...region },
  )
}

test('a missing texture renders the diagnostic placeholder close up', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await expect(page.getByTestId('missing')).toContainText('lab:block:moss_brick')
  await expect(page.getByTestId('keys')).not.toContainText('lab:block:moss_brick')
  await page.getByRole('button', { name: '近景' }).click()
  const region = { x0: 0.42, x1: 0.58, y0: 0.32, y1: 0.68 }
  await expect.poll(async () => (await bands(page, region)).counts.magenta).toBeGreaterThan(20)
  const { counts, unexpected } = await bands(page, region)
  expect(counts.black).toBeGreaterThan(20)
  expect(unexpected).toEqual([])
})

test('replacing one texture keeps the texture index and block IDs stable', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  const listing = page.getByTestId('keys')
  const before = await listing.textContent()
  expect(before).toContain('lab:block:grass')
  const canvas = page.getByRole('dialog').locator('canvas')
  const shot = await canvas.screenshot()
  await page.getByRole('button', { name: '替换纹理' }).click()
  await expect(page.locator('.notice')).toContainText('未改变')
  expect(await listing.textContent()).toBe(before)
  await expect.poll(async () => !(await canvas.screenshot()).equals(shot)).toBe(true)
})

test('a close view keeps pixel edges crisp', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.getByRole('button', { name: '近景' }).click()
  await expect
    .poll(
      async () => (await bands(page, { x0: 0.42, x1: 0.58, y0: 0.32, y1: 0.68 })).counts.magenta,
    )
    .toBeGreaterThan(20)
  const canvas = page.getByRole('dialog').locator('canvas')
  await canvas.screenshot({ path: 'dist/material/t02-near.png' })
  const shot = await canvas.screenshot()
  const row = await page.evaluate(
    async ({ base64 }) => {
      const bitmap = await globalThis.createImageBitmap(
        await (await fetch('data:image/png;base64,' + base64)).blob(),
      )
      const ctx = new globalThis.OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
      ctx.drawImage(bitmap, 0, 0)
      const y = Math.round(bitmap.height * 0.55)
      const runs = []
      for (let x = Math.floor(bitmap.width * 0.42); x < Math.ceil(bitmap.width * 0.58); x++) {
        const [r, g, b] = ctx.getImageData(x, y, 1, 1).data
        const band =
          r > 215 && g < 40 && b > 215 ? 'magenta' : r < 40 && g < 40 && b < 40 ? 'black' : 'other'
        runs.push(band)
      }
      return runs
    },
    { base64: shot.toString('base64') },
  )
  expect(row.filter((band) => band === 'other')).toEqual([])
  const sharp = row.some((band, i) => i > 0 && band !== row[i - 1])
  expect(sharp, 'the checker boundary is an abrupt texel edge').toBe(true)
})

test('an oblique far view keeps adjacent materials from bleeding', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.getByRole('button', { name: '远景' }).click()
  // The right half contains only the calibration strip and the sky.
  const region = { x0: 0.5, x1: 0.95, y0: 0.4, y1: 0.62 }
  await expect.poll(async () => (await bands(page, region)).counts.white).toBeGreaterThan(50)
  const canvas = page.getByRole('dialog').locator('canvas')
  await canvas.screenshot({ path: 'dist/material/t02-far.png' })
  const { counts, unexpected } = await bands(page, region)
  expect(counts.black).toBeGreaterThan(50)
  expect(counts.magenta).toBe(0)
  expect(unexpected).toEqual([])
})

test('the far strip samples smaller mips on top and level zero on the side', async ({ page }) => {
  await page.addInitScript(() => {
    const proto = globalThis.GPUQueue.prototype
    const write = proto.writeTexture
    proto.writeTexture = function (destination, pixels, ...rest) {
      if (destination.texture.label === 'material tiles' && destination.mipLevel > 0) {
        // Mark only nonzero levels. The original black/white tiles are solid
        // at every level, so the unmodified screenshot alone cannot prove LOD.
        pixels = new Uint8Array(pixels.byteLength)
        for (let i = 0; i < pixels.length; i += 4) pixels.set([255, 0, 255, 255], i)
      }
      return write.call(this, destination, pixels, ...rest)
    }
  })
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.getByRole('button', { name: '远景' }).click()
  const top = { x0: 0.5, x1: 0.95, y0: 0.42, y1: 0.44 }
  await expect.poll(async () => (await bands(page, top)).counts.magenta).toBeGreaterThan(300)
  const side = await bands(page, { ...top, y0: 0.46, y1: 0.55 })
  expect(side.counts.magenta).toBe(0)
  expect(side.counts.black).toBeGreaterThan(50)
  expect(side.counts.white).toBeGreaterThan(50)
  await page
    .getByRole('dialog')
    .locator('canvas')
    .screenshot({ path: 'dist/material/t02-mips.png' })
})

test('the frame separates opaque, cutout and translucent queues', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await expect(page.getByTestId('plan')).toContainText(/Opaque.*Cutout.*Translucent/s)
  await page.evaluate(() => {
    const proto = globalThis.GPURenderPassEncoder.prototype
    const draw = proto.draw
    const counts = (globalThis.queueDraws = [])
    proto.draw = function (vertices, instances, ...rest) {
      if (vertices === 36) counts.push(instances)
      return draw.call(this, vertices, instances, ...rest)
    }
  })
  await page.getByRole('button', { name: '交叠' }).click()
  await page.waitForFunction(() => globalThis.queueDraws.length >= 3)
  const counts = await page.evaluate(() => globalThis.queueDraws.slice(-3))
  expect(counts).toEqual([37, 1, 2])
})

test('leaves, glass and water overlap in a fixed screenshot', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.getByRole('button', { name: '交叠' }).click()
  const region = { x0: 0.44, x1: 0.56, y0: 0.38, y1: 0.72 }
  const canvas = page.getByRole('dialog').locator('canvas')
  await expect.poll(async () => (await composition(page, region)).green).toBeGreaterThan(20)
  await canvas.screenshot({ path: 'dist/material/t03-overlap.png' })
  const { green, blend, black, pureGlass, pureWater } = await composition(page, region)
  expect(green).toBeGreaterThan(20)
  expect(blend).toBeGreaterThan(20)
  expect(black).toBeLessThan(10)
  expect(pureGlass + pureWater).toBeLessThan(10)
})

test('translucent faces remain visible from opposite directions', async ({ page }) => {
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.getByRole('button', { name: '交叠' }).click()
  const canvas = page.getByRole('dialog').locator('canvas')
  for (const angle of [45, 225]) {
    await page.getByRole('slider').fill(String(angle))
    await expect
      .poll(async () => {
        const region = { x0: 0.46, x1: 0.54, y0: 0.35, y1: 0.4 }
        return (await composition(page, region)).blend
      })
      .toBeGreaterThan(100)
    await canvas.screenshot({ path: 'dist/material/t03-overlap-' + angle + '.png' })
  }
})

/** Count leaf greens, composited blends, and unblended translucent pixels. */
async function composition(page, region) {
  const canvas = page.getByRole('dialog').locator('canvas')
  const shot = await canvas.screenshot()
  return page.evaluate(
    async ({ base64, x0, x1, y0, y1 }) => {
      const bitmap = await globalThis.createImageBitmap(
        await (await fetch('data:image/png;base64,' + base64)).blob(),
      )
      const ctx = new globalThis.OffscreenCanvas(bitmap.width, bitmap.height).getContext('2d')
      ctx.drawImage(bitmap, 0, 0)
      const pure = [
        [47, 122, 51], // leaves
        [32, 48, 72], // sky
        [0, 0, 0],
        [255, 255, 255],
        [159, 216, 232], // glass
        [47, 111, 208], // water
        [79, 143, 63],
        [93, 163, 76],
        [124, 127, 136],
        [106, 109, 118],
        [255, 0, 255],
      ]
      const near = ([r, g, b], [pr, pg, pb]) =>
        Math.abs(r - pr) < 25 && Math.abs(g - pg) < 25 && Math.abs(b - pb) < 25
      const out = { green: 0, blend: 0, black: 0, pureGlass: 0, pureWater: 0 }
      for (let y = Math.floor(y0 * bitmap.height); y < Math.ceil(y1 * bitmap.height); y += 2) {
        for (let x = Math.floor(x0 * bitmap.width); x < Math.ceil(x1 * bitmap.width); x += 2) {
          const pixel = Array.from(ctx.getImageData(x, y, 1, 1).data).slice(0, 3)
          if (near(pixel, [47, 122, 51])) out.green++
          else if (near(pixel, [0, 0, 0])) out.black++
          else if (near(pixel, [159, 216, 232])) out.pureGlass++
          else if (near(pixel, [47, 111, 208])) out.pureWater++
          else if (!pure.some((tile) => near(pixel, tile))) out.blend++
        }
      }
      return out
    },
    { base64: shot.toString('base64'), ...region },
  )
}

/** Count live GPU textures across hot swaps. */
function trackTextures(page) {
  return page.addInitScript(() => {
    const live = (globalThis.live = { textures: 0, arrays: 0, destroyed: [], errors: 0 })
    const request = globalThis.GPUAdapter.prototype.requestDevice
    globalThis.GPUAdapter.prototype.requestDevice = async function (...args) {
      const device = await request.apply(this, args)
      globalThis.device = device
      device.addEventListener('uncapturederror', () => live.errors++)
      const create = device.createTexture.bind(device)
      device.createTexture = (...args) => {
        const array = args[0].label === 'material tiles' ? ++live.arrays : 0
        if (array && globalThis.rejectUpload) {
          // A real asynchronous validation error on queue.writeTexture.
          args[0] = { ...args[0], usage: globalThis.GPUTextureUsage.TEXTURE_BINDING }
        }
        live.textures++
        const texture = create(...args)
        const destroy = texture.destroy.bind(texture)
        texture.destroy = () => {
          if (array) live.destroyed.push(array)
          live.textures--
          destroy()
        }
        return texture
      }
      return device
    }
  })
}

test('a failed resource swap keeps the previous working set', async ({ page }) => {
  await trackTextures(page)
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  const canvas = page.getByRole('dialog').locator('canvas')
  const shot = await canvas.screenshot()
  const baseline = await page.evaluate(() => globalThis.live.textures)
  expect(baseline).toBeGreaterThan(0)
  await page.getByRole('button', { name: '异常替换' }).click()
  await expect(page.locator('.notice')).toContainText('已保留上一套资源')
  await expect.poll(async () => (await canvas.screenshot()).equals(shot)).toBe(true)
  expect(await page.evaluate(() => globalThis.live.textures)).toBe(baseline)
})

test('GPU write failure preserves the old array and CPU state through reconnect', async ({
  page,
}) => {
  await trackTextures(page)
  await page.goto('./#/materials')
  const status = page.getByRole('status').first()
  await expect(status).toContainText('已呈现', { timeout: 20000 })
  const canvas = page.getByRole('dialog').locator('canvas')
  const before = await canvas.screenshot()
  const baseline = await page.evaluate(() => globalThis.live.textures)
  await page.evaluate(() => {
    globalThis.rejectUpload = true
  })
  const swap = page.getByRole('button', { name: '替换纹理' })
  await swap.click()
  await expect(page.locator('.notice')).toContainText('已保留上一套资源：贴图上传失败')
  expect(await page.evaluate(() => globalThis.live)).toEqual({
    textures: baseline,
    arrays: 2,
    destroyed: [2],
    errors: 0,
  })
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(true)
  // Force a new draw so a stale canvas cannot disguise a broken binding.
  await page.getByRole('slider').fill('45')
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false)
  await page.getByRole('slider').fill('25')
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(true)
  await page.evaluate(() => {
    globalThis.rejectUpload = false
    globalThis.device.destroy()
  })
  await expect(page.getByRole('alert')).toContainText('设备已丢失')
  await page.getByRole('button', { name: '重新连接' }).click()
  await expect(status).toContainText('已呈现', { timeout: 20000 })
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(true)
  await swap.click()
  await expect(page.locator('.notice')).toContainText('已替换')
  await expect.poll(async () => (await canvas.screenshot()).equals(before)).toBe(false)
})

test('closing the lab during validation releases both arrays', async ({ page }) => {
  await trackTextures(page)
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  await page.evaluate(() => {
    const device = globalThis.device
    const pop = device.popErrorScope.bind(device)
    const gate = new Promise((resolve) => {
      globalThis.resumeUpload = resolve
    })
    device.popErrorScope = async () => {
      const result = await pop()
      await gate
      return result
    }
  })
  const swap = page.getByRole('button', { name: '替换纹理' })
  await swap.click()
  await expect(swap).toBeDisabled()
  expect(await page.evaluate(() => globalThis.live.destroyed)).toEqual([])
  await page.getByRole('button', { name: '返回' }).click()
  await expect.poll(() => page.evaluate(() => globalThis.live.destroyed)).toEqual([1])
  await page.evaluate(() => globalThis.resumeUpload())
  await expect.poll(() => page.evaluate(() => globalThis.live.destroyed)).toEqual([1, 2])
  expect(await page.evaluate(() => globalThis.live.textures)).toBe(0)
})

test('a successful resource swap releases the previous GPU texture', async ({ page }) => {
  await trackTextures(page)
  await page.goto('./#/materials')
  await expect(page.getByRole('status').first()).toContainText('已呈现', { timeout: 20000 })
  const canvas = page.getByRole('dialog').locator('canvas')
  const shot = await canvas.screenshot()
  const baseline = await page.evaluate(() => globalThis.live.textures)
  for (let round = 0; round < 3; round++) {
    await page.getByRole('button', { name: '替换纹理' }).click()
    await expect(page.locator('.notice')).toContainText('未改变')
    expect(await page.evaluate(() => globalThis.live.textures)).toBe(baseline)
    expect(await page.evaluate(() => globalThis.live.destroyed)).toEqual(
      [1, 2, 3].slice(0, round + 1),
    )
  }
  await expect.poll(async () => !(await canvas.screenshot()).equals(shot)).toBe(true)
})
