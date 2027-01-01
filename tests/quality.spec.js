import { mkdirSync, writeFileSync } from 'node:fs'
import { expect, test } from '@playwright/test'
import { simulateLock } from './play-helpers.js'
import { resumeAtSummit } from './world-fixtures.js'

// Visual comparison in the real playable scene. No performance gate.
const presets = {
  economy: [1920, 1080, 64, 16384],
  balanced: [2560, 1440, 256, 32768],
  fine: [3200, 1800, 512, 65536],
  cine: [3840, 2160, 2048, 131072],
}
const filter = process.env.CV_QUALITY
const dir = 'dist/play/quality'

// A completed upload alone cannot catch a culled or fully fogged peak.
// Project the top of block Y=2428 and find the first contrasting pixel
// relative to the clear sky above it. Allow for rounding the mouse yaw.
async function peakOffset(page, png, eyeY, distance, pitch) {
  return page.evaluate(
    async ({ base64, eyeY, distance, pitch }) => {
      const bitmap = await globalThis.createImageBitmap(
        await (await fetch('data:image/png;base64,' + base64)).blob(),
      )
      const focal = bitmap.height / (2 * Math.tan((35 * Math.PI) / 180))
      const y = bitmap.height / 2 + focal * Math.tan(pitch + Math.atan2(eyeY - 2429, distance))
      const ctx = new globalThis.OffscreenCanvas(7, 15).getContext('2d')
      ctx.drawImage(bitmap, 3 - bitmap.width / 2, 7 - Math.round(y))
      bitmap.close()
      const pixels = ctx.getImageData(0, 0, 7, 15).data
      const row = 7 * 4
      for (let i = row; i < pixels.length; i++) {
        if (Math.abs(pixels[i] - pixels[i % row]) > 32) return Math.floor(i / row) - 7
      }
      return null
    },
    { base64: png.toString('base64'), eyeY, distance, pitch },
  )
}

test.skip(!filter, 'Opt-in native resolution comparison')
test.use({
  deviceScaleFactor: 1,
  serviceWorkers: 'block',
  trace: 'off',
  launchOptions: { channel: 'msedge', args: ['--use-angle=metal', '--enable-gpu'] },
})
for (const quality of !filter || filter === '1' ? Object.keys(presets) : filter.split(',')) {
  if (!Object.hasOwn(presets, quality)) throw new Error('Unknown CV_QUALITY preset ' + quality)
  const [width, height, radius, budgetKiB] = presets[quality]
  test.describe(quality, () => {
    test.use({ viewport: { width, height } })
    test('native resolution, full horizon and a turn without reloading', async ({ page }) => {
      test.setTimeout(150000)
      const errors = []
      page.on('pageerror', (error) => errors.push(error.message))
      await simulateLock(page)
      await page.addInitScript((quality) => {
        globalThis.localStorage.setItem('craftverse.settings.1', JSON.stringify({ quality }))
        globalThis.gpuErrors = []
        const request = globalThis.GPUAdapter.prototype.requestDevice
        globalThis.GPUAdapter.prototype.requestDevice = async function (...args) {
          const device = await request.apply(this, args)
          device.addEventListener('uncapturederror', (e) =>
            globalThis.gpuErrors.push(e.error.message),
          )
          globalThis.flush = () => device.queue.onSubmittedWorkDone()
          return device
        }
      }, quality)
      // Observe the same real peak at each preset's nominal distance.
      // Cine uses the original 32,582 m line of sight from another peak.
      const cine = quality === 'cine'
      const distance = cine ? 32582 : Math.floor((radius * 16) / 1000) * 1000
      const canvas = await resumeAtSummit(page, cine ? undefined : [21894 - distance, 2577, 7324])
      await canvas.click()
      await page.keyboard.press('F1')
      const look = (movementX, movementY) =>
        page.evaluate(
          (delta) => globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', delta)),
          { movementX, movementY },
        )
      await look(cine ? 417 : 0, -80)
      await expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 30000 })
      const ready = new RegExp(
        '^' + [radius, radius, budgetKiB * 1024].join(',') + ',[0-9]+,0,4,100,[1-9][0-9]*$',
      )
      await expect(canvas).toHaveAttribute('data-horizon', ready, { timeout: 100000 })
      const capture = async (view) => {
        await page.evaluate(() => globalThis.flush())
        const state = await canvas.evaluate((el) => ({
          width: el.width,
          height: el.height,
          ...el.dataset,
        }))
        expect([state.width, state.height]).toEqual([width, height])
        expect(state.horizon).toMatch(ready)
        const [x, y, z] = state.eye.split(',').map(Number)
        expect(Math.abs(Math.hypot(21894.5 - x, 7324.5 - z) - distance)).toBeLessThan(1)
        expect(y).toBeGreaterThan(2573)
        expect(Number(state.horizon.split(',')[7])).toBeLessThanOrEqual(budgetKiB * 1024)
        mkdirSync(dir, { recursive: true })
        const png = await page.screenshot({ path: dir + '/' + quality + '-' + view + '.png' })
        if (view === 'skyline') {
          const pitch = Number(state.view.split(',')[1])
          state.peakOffset = await peakOffset(page, png, y, distance, pitch)
          expect(state.peakOffset).not.toBeNull()
          expect(Math.abs(state.peakOffset)).toBeLessThanOrEqual(2)
        }
        return state
      }
      const skyline = await capture('skyline')
      expect(Number(skyline.view.split(',')[0])).toBeCloseTo(cine ? 1.0425 : 0, 3)
      expect(Number(skyline.view.split(',')[1])).toBeCloseTo(-0.28, 3)
      await look(0, 282)
      await expect(canvas).toHaveAttribute('data-view', /,-0\.98/)
      const slope = await capture('slope')
      await look(1257, -282)
      await expect(canvas).toHaveAttribute('data-view', /^[34]\./)
      await expect(canvas).toHaveAttribute('data-horizon', skyline.horizon)
      await expect
        .poll(async () => (await canvas.getAttribute('data-render')).split(',').slice(1, 3))
        .toEqual(['0', '0'])
      const back = await capture('reverse')
      expect(back.view).not.toBe(skyline.view)
      expect(back.horizon).toBe(skyline.horizon)
      expect(errors).toEqual([])
      expect(await page.evaluate(() => globalThis.gpuErrors)).toEqual([])
      writeFileSync(
        dir + '/' + quality + '.json',
        JSON.stringify({ skyline, slope, back }, null, 2),
      )
    })
  })
}
