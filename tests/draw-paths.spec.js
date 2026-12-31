import { test, expect } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { simulateLock, start } from './play-helpers.js'

test.skip(process.env.CV_RENDER_PROBE !== '1', 'Opt-in renderer experiment')
const channel = process.env.CV_EDGE ? 'msedge' : 'chromium'
test.use({
  viewport: { width: 1920, height: 1080 },
  trace: 'off',
  serviceWorkers: 'block',
  launchOptions: { channel, args: ['--use-angle=metal', '--enable-gpu'] },
})
for (const [index, path] of ['direct', 'pool', 'indirect', 'fixed', 'depth'].entries()) {
  test(path, async ({ page, browser }) => {
    await simulateLock(page)
    await page.addInitScript((i) => {
      globalThis.sessionStorage.drawProbe = String(i)
      const adapter = globalThis.GPUAdapter.prototype
      const original = adapter.requestDevice
      adapter.requestDevice = async function (...args) {
        const device = await original.apply(this, args)
        const { vendor, architecture, isFallbackAdapter } = this.info
        const stats = (globalThis.probe = {
          vendor,
          architecture,
          isFallbackAdapter,
          features: [...this.features],
          errors: [],
          submits: 0,
        })
        device.addEventListener('uncapturederror', (e) => stats.errors.push(e.error.message))
        const submit = device.queue.submit.bind(device.queue)
        device.queue.submit = (...a) => {
          stats.submits++
          return submit(...a)
        }
        globalThis.flush = () => device.queue.onSubmittedWorkDone()
        return device
      }
    }, index)
    const canvas = await start(page)
    await expect(canvas).toHaveAttribute('data-probe', String(index))
    await canvas.click()
    const result = await canvas.evaluate(async (el) => {
      const frame = () => new Promise((r) => globalThis.requestAnimationFrame(r))
      const frames = []
      const key = (code, down) =>
        globalThis.dispatchEvent(new globalThis.KeyboardEvent(down ? 'keydown' : 'keyup', { code }))
      for (let i = 0; i < 55; i++) await frame()
      for (let n = 0; n < 2; n++) {
        key('Space', true)
        key('Space', false)
      }
      key('Space', true)
      let last = await frame()
      for (let i = 0; i < 180; i++) {
        if (i === 28) {
          key('Space', false)
          key('KeyW', true)
        }
        if (i === 135) key('KeyW', false)
        globalThis.dispatchEvent(
          new globalThis.MouseEvent('mousemove', { movementX: i >= 40 && i < 120 ? 31 : 0 }),
        )
        const prev = globalThis.probe.submits
        const now = await frame()
        const [draws, bytes, missing, memory] = el.dataset.render.split(',').map(Number)
        frames.push({
          dt: now - last,
          draws,
          bytes,
          missing,
          memory,
          submits: globalThis.probe.submits - prev,
        })
        last = now
      }
      await globalThis.flush()
      return { device: globalThis.probe, frames }
    })
    const { frames, device } = result
    expect(device.errors).toEqual([])
    expect(device.isFallbackAdapter).toBeFalsy()
    expect(device.vendor).toMatch(/apple|intel|amd|nvidia/i)
    expect(frames.every((f) => f.submits === 1 && f.draws > 0)).toBeTruthy()
    const sorted = frames.map((f) => f.dt).sort((a, b) => a - b)
    const summary = {
      channel,
      version: browser.version(),
      path,
      p95: sorted[170],
      p99: sorted[178],
      upload: frames.reduce((n, r) => n + r.bytes, 0),
      buffers: Math.max(...frames.map((r) => r.memory)),
      draws: frames.reduce((n, r) => n + r.draws, 0),
    }
    mkdirSync('dist/draw', { recursive: true })
    writeFileSync(
      'dist/draw/' + channel + '-' + path + '.json',
      JSON.stringify({ summary, ...result }),
    )
    console.log(JSON.stringify(summary))
  })
}
