import { test, expect } from '@playwright/test'
import { cpus, platform, release } from 'node:os'
import { mkdirSync, writeFileSync } from 'node:fs'
import { start, simulateLock } from './play-helpers.js'

test.use({
  viewport: { width: 1920, height: 1080 },
  deviceScaleFactor: 1,
  trace: 'off',
  serviceWorkers: 'block',
  launchOptions: { channel: 'msedge', args: ['--use-angle=metal', '--enable-gpu'] },
})
test.skip(process.env.CV_DYNAMIC !== '1', 'Edge hardware baseline')

function summarize(rows) {
  const values = rows.map((r) => r.interval).sort((a, b) => a - b)
  const quantile = (q) => values[Math.ceil(values.length * q) - 1]
  const max = (key) => Math.max(...rows.map((r) => r[key]))
  return {
    frames: rows.length,
    p95: quantile(0.95),
    p99: quantile(0.99),
    maxDraws: max('draws'),
    maxUpload: max('uploaded'),
    maxQueue: max('queued'),
    peakBuffers: max('buffers'),
    peakWasm: max('wasm'),
    peakReserved: max('reserved'),
  }
}

const tiers = process.env.CV_TIERS ? [256, 0, 128, 512, 1024, 2048, 4096] : [256]
const runs = tiers.flatMap((radius) => [false, true].map((isolated) => ({ radius, isolated })))
for (const { radius, isolated } of runs) {
  const mode = (isolated ? 'isolated' : 'ordinary') + (process.env.CV_TIERS ? '-' + radius : '')
  test('1080p live world ' + mode, async ({ page, browser }) => {
    test.setTimeout(120000)
    if (isolated)
      await page.route('**/*', async (route) => {
        if (!route.request().isNavigationRequest() && !route.request().url().includes('.worker-'))
          return route.continue()
        const response = await route.fetch()
        await route.fulfill({
          response,
          headers: {
            ...response.headers(),
            'Cross-Origin-Opener-Policy': 'same-origin',
            'Cross-Origin-Embedder-Policy': 'require-corp',
          },
        })
      })
    await simulateLock(page)
    await page.addInitScript(
      (distance) =>
        globalThis.localStorage.setItem('craftverse.settings.1', JSON.stringify({ distance })),
      radius,
    )
    await page.addInitScript(() => {
      const request = globalThis.GPUAdapter.prototype.requestDevice
      globalThis.GPUAdapter.prototype.requestDevice = async function (...args) {
        const device = await request.apply(this, args)
        const { vendor, architecture, description, isFallbackAdapter } = this.info
        const state = (globalThis.deviceStats = {
          vendor,
          architecture,
          description,
          isFallbackAdapter,
          submits: 0,
          errors: [],
          destroyed: false,
        })
        device.addEventListener('uncapturederror', (e) => state.errors.push(e.error.message))
        const submit = device.queue.submit.bind(device.queue)
        device.queue.submit = (...args) => {
          state.submits++
          return submit(...args)
        }
        const destroy = device.destroy.bind(device)
        device.destroy = () => {
          state.destroyed = true
          destroy()
        }
        globalThis.flush = () => device.queue.onSubmittedWorkDone()
        return device
      }
      globalThis.addEventListener('cv-release', (e) => {
        globalThis.exitStats = { state: globalThis.deviceStats, release: e.detail }
      })
    })
    const canvas = await start(page)
    const begin = Date.now()
    await canvas.click()
    await page.keyboard.press('9')
    await expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 30000 })
    const warmupMs = Date.now() - begin
    const run = await canvas.evaluate(async (el) => {
      const frame = () => new Promise((resolve) => globalThis.requestAnimationFrame(resolve))
      const key = (code, down) =>
        globalThis.dispatchEvent(new globalThis.KeyboardEvent(down ? 'keydown' : 'keyup', { code }))
      const read = (k) => el.dataset[k].split(',').map(Number)
      const rows = []
      let last = await frame()
      let submits = globalThis.deviceStats.submits
      async function sample(phase) {
        const now = await frame()
        const [draws, uploaded, missing, buffers] = read('render')
        const [ready, queued, running, reserved] = read('stream')
        const count = globalThis.deviceStats.submits
        rows.push({
          phase,
          horizon: read('horizon'),
          interval: now - last,
          submits: count - submits,
          draws,
          uploaded,
          dynamic: Number(el.dataset.dynamicBytes),
          missing,
          buffers,
          ready,
          queued,
          running,
          reserved,
          wasm: Number(el.dataset.wasm),
          eye: read('eye'),
          view: read('view'),
          edits: Number(el.dataset.edits),
        })
        last = now
        submits = count
      }
      for (let i = 0; i < 60; i++) await sample('warmup')
      for (let i = 0; i < 120; i++) {
        for (const event of ['mousedown', 'mouseup'])
          el.dispatchEvent(
            new globalThis.MouseEvent(event, { button: i % 2 ? 0 : 2, bubbles: true }),
          )
        await sample('edit')
      }
      for (let n = 0; n < 2; n++) {
        key('Space', true)
        key('Space', false)
      }
      key('Space', true)
      const base = read('eye')
      // Clear the hillside and canopy before the measured 48-block traverse.
      for (let i = 0; i < 240 && read('eye')[1] < base[1] + 24; i++) await sample('ascent')
      key('Space', false)
      key('KeyW', true)
      for (let i = 0; i < 400 && read('eye')[0] < base[0] + 48; i++) await sample('move')
      key('KeyW', false)
      for (let i = 0; i < 120; i++) {
        globalThis.dispatchEvent(
          new globalThis.MouseEvent('mousemove', {
            movementX:
              Math.round(((i + 1) * Math.PI * 400) / 120) - Math.round((i * Math.PI * 400) / 120),
          }),
        )
        await sample('turn')
      }
      key('KeyW', true)
      for (let i = 0; i < 400 && read('eye')[0] > base[0] + 0.5; i++) await sample('return')
      key('KeyW', false)
      for (let i = 0; i < 90; i++) await sample('stop')
      await globalThis.flush()
      return {
        rows,
        width: el.width,
        height: el.height,
        isolated: globalThis.crossOriginIsolated,
        base,
      }
    })
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '返回主菜单' }).click()
    await expect(page.locator('.session')).toHaveCount(0)
    const exit = await page.evaluate(() => globalThis.exitStats)
    const { state } = exit
    const summary = Object.fromEntries(
      Object.entries(Object.groupBy(run.rows, (r) => r.phase)).map(([phase, rows]) => [
        phase,
        summarize(rows),
      ]),
    )
    const overall = summarize(
      run.rows.filter((r) => ['edit', 'move', 'turn', 'return'].includes(r.phase)),
    )
    const ready = run.rows.findIndex((r) => r.horizon[1] === radius && r.horizon[4] === 0)
    const coverage = {
      requested: radius,
      actual: run.rows.at(-1).horizon[1],
      firstFullMs:
        ready < 0
          ? null
          : warmupMs + run.rows.slice(0, ready + 1).reduce((n, r) => n + r.interval, 0),
      fullFrames:
        run.rows.filter((r) => r.horizon[1] === radius && r.horizon[4] === 0).length /
        run.rows.length,
      totalUpload: run.rows.reduce((n, r) => n + r.uploaded, 0),
      peakCache: Math.max(...run.rows.map((r) => r.horizon[3])),
      peakMesh: Math.max(...run.rows.map((r) => r.horizon[7])),
    }
    const machine = {
      browser: browser.version(),
      platform: platform(),
      release: release(),
      cpu: cpus()[0].model,
    }
    mkdirSync('dist/play', { recursive: true })
    writeFileSync(
      'dist/play/' + mode + '.json',
      JSON.stringify({ machine, mode, exit, summary, overall, coverage, ...run }, null, 2),
    )
    console.log(mode, overall, exit)
    expect([run.width, run.height, run.isolated]).toEqual([1920, 1080, isolated])
    expect(ready).toBeGreaterThanOrEqual(0)
    expect(run.rows.slice(-30).every((r) => r.horizon[1] === radius && r.horizon[4] === 0)).toBe(
      true,
    )
    expect(state.isFallbackAdapter).toBeFalsy()
    expect([state.vendor, state.description, state.architecture].join(' ')).toMatch(
      /apple|nvidia|intel|amd/i,
    )
    expect(state.errors).toEqual([])
    expect(state.destroyed).toBe(true)
    expect(exit.release).toEqual([0, 0, 0, 0, 0])
    expect(run.rows.every((r) => r.submits === 1 && r.draws > 0 && r.uploaded <= 1048576)).toBe(
      true,
    )
    expect(run.rows.at(-1).edits).toBe(120)
    expect(Math.max(...run.rows.map((r) => r.eye[0]))).toBeGreaterThanOrEqual(run.base[0] + 48)
    expect(run.rows.at(-1).eye[0]).toBeLessThanOrEqual(run.base[0] + 0.5)
    expect(
      run.rows
        .slice(-30)
        .every(
          (r) => r.uploaded === r.dynamic && r.missing === 0 && r.queued === 0 && r.ready === 25,
        ),
    ).toBe(true)
  })
}
