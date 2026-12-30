import { execFileSync } from 'node:child_process'
import { test, expect } from '@playwright/test'
import { mkdirSync, writeFileSync } from 'node:fs'
import { cpus, arch, platform, release } from 'node:os'

const edge = process.env.CV_EDGE === '1'
test.use({
  viewport: { width: 1920, height: 1080 },
  deviceScaleFactor: 1,
  launchOptions: edge
    ? { channel: 'msedge', args: ['--use-angle=metal', '--enable-gpu'] }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
  trace: 'off',
})

async function capture(page, browser, name, query = '') {
  const failures = []
  page.on('pageerror', (e) => failures.push(e.message))
  await page.addInitScript(() => {
    const draw = globalThis.GPURenderPassEncoder.prototype.draw
    globalThis.GPURenderPassEncoder.prototype.draw = function (...args) {
      if (args[0] === 6 && args[1] >= 4096) {
        const stats = globalThis.captureStats
        stats.terrainDraws++
        stats.minPatches = Math.min(stats.minPatches, args[1])
        stats.maxPatches = Math.max(stats.maxPatches, args[1])
      }
      return draw.apply(this, args)
    }
    const request = globalThis.GPUAdapter.prototype.requestDevice
    globalThis.GPUAdapter.prototype.requestDevice = async function (...args) {
      const device = await request.apply(this, args)
      const { vendor, architecture, description, isFallbackAdapter } = this.info
      const stats = (globalThis.captureStats = {
        vendor,
        architecture,
        description,
        isFallbackAdapter,
        errors: [],
        submits: 0,
        isolated: globalThis.crossOriginIsolated,
        terrainDraws: 0,
        minPatches: Infinity,
        maxPatches: 0,
      })
      device.addEventListener('uncapturederror', (e) => stats.errors.push(e.error.message))
      const submit = device.queue.submit.bind(device.queue)
      device.queue.submit = (...args) => {
        stats.submits++
        return submit(...args)
      }
      globalThis.loseDevice = () => device.destroy()
      globalThis.flush = () => device.queue.onSubmittedWorkDone()
      return device
    }
  })
  await page.goto('./' + query + '#/benchmark')
  const panel = page.getByTestId('benchmark')
  await expect(panel).toHaveAttribute('data-report', /.+/, { timeout: 120000 })
  const report = JSON.parse(await panel.getAttribute('data-report'))
  const adapter = await page.evaluate(async () => {
    await globalThis.flush()
    return globalThis.captureStats
  })
  const info = [adapter.vendor, adapter.architecture, adapter.description].join(' ')
  const kind =
    adapter.isFallbackAdapter || /swiftshader|software|llvmpipe/i.test(info)
      ? 'software'
      : /apple|intel|amd|nvidia/i.test(info)
        ? 'hardware'
        : 'unknown'
  const dir = 'dist/benchmark/' + kind
  mkdirSync(dir, { recursive: true })
  await page
    .getByRole('dialog')
    .locator('canvas')
    .screenshot({ path: dir + '/' + name + '.png' })
  const machine = {
    browser: browser.version(),
    platform: platform(),
    release: release(),
    arch: arch(),
    cpu: cpus()[0].model,
    adapter,
    kind,
  }
  writeFileSync(dir + '/' + name + '.json', JSON.stringify({ ...machine, ...report }, null, 2))
  console.log(
    name,
    adapter,
    report.rows.map((r) => r.frames),
  )
  const native = JSON.parse(
    execFileSync(
      'cargo',
      ['run', '--quiet', '--locked', '-p', 'craftverse-headless', '--', '--benchmark'],
      { encoding: 'utf8' },
    ),
  )
  writeFileSync(dir + '/native.json', JSON.stringify(native, null, 2))
  expect(native.revision).toBe(120)
  expect(native.edits).toHaveLength(120)
  expect(report.receipt).toEqual(native)
  expect(failures).toEqual([])
  expect(adapter.errors).toEqual([])
  expect(adapter.submits).toBeGreaterThan(360)
  expect(adapter.terrainDraws).toBe(adapter.submits)
  expect(adapter.minPatches).toBe(report.terrain.patches)
  expect(adapter.maxPatches).toBe(report.terrain.patches)
  expect(kind).toBe(edge ? 'hardware' : 'software')
  expect(report.rows.map((r) => r.phase)).toEqual(['still', 'flight', 'edit'])
  for (const row of report.rows) {
    expect(row.samples).toHaveLength(120)
    expect(row.frames.p50).toBeGreaterThan(0)
    expect(row.frames.p99).toBeGreaterThanOrEqual(row.frames.p95)
    expect(row.peakBuffers).toBeGreaterThan(0)
    expect(row.peakWasm).toBeGreaterThan(0)
  }
  expect(report.rows[0].mesh.p50).toBeNull()
  expect(report.rows[2].mesh.p95).not.toBeNull()
  expect(report.rows[2].uploaded).toBeGreaterThan(report.rows[0].uploaded)
  return report
}

test('collect real frame intervals and completed WebGPU submissions', async ({ page, browser }) => {
  test.setTimeout(150000)
  const report = await capture(page, browser, 'baseline')
  expect(report.terrain.reach).toBe(4096)
  expect(report.terrain.ready).toBe(report.terrain.planned)
  expect(report.rows.flatMap((row) => row.samples).every((s) => s.scale === 1)).toBe(true)
  expect(new Set(report.rows[2].samples.map((s) => s.faces)).size).toBeGreaterThan(10)
  const dialog = page.getByRole('dialog')
  const canvas = dialog.locator('canvas')
  const status = dialog.getByRole('status')
  const dir = 'dist/benchmark/' + (edge ? 'hardware' : 'software')
  const day = await canvas.screenshot()
  await dialog.getByRole('checkbox').check()
  const night = await canvas.screenshot({ path: dir + '/night.png' })
  expect(day.equals(night)).toBe(false)
  await dialog.getByRole('combobox').selectOption('bloom')
  await expect(status).toHaveText('已呈现 · 辉光')
  expect((await canvas.screenshot({ path: dir + '/bloom.png' })).equals(night)).toBe(false)
  await dialog.getByRole('combobox').selectOption('invalid')
  await expect(status).toContainText('已恢复默认管线')
  expect((await canvas.screenshot()).equals(night)).toBe(true)
  await dialog.getByRole('checkbox').uncheck()
  expect((await canvas.screenshot()).equals(day)).toBe(true)
  await page.evaluate(() => globalThis.loseDevice())
  await expect(page.getByTestId('benchmark')).toHaveAttribute('data-report', '')
  await dialog.getByRole('button', { name: '开始回放' }).click()
  await expect(status).toContainText('种子')
  await expect(status).toHaveText('静止', { timeout: 10000 })
})

for (const [locale, title] of [
  ['en-GB', 'Valley benchmark'],
  ['fr-FR', '山谷基准'],
]) {
  test.describe(locale, () => {
    test.use({ locale })
    test('localizes the benchmark and cancels when closed', async ({ page }) => {
      await page.goto('./#/benchmark')
      await expect(page.getByRole('heading', { name: title })).toBeVisible()
      await page.keyboard.press('Escape')
      await expect(page.getByTestId('benchmark')).toHaveCount(0)
    })
  })
}

for (const [name, query] of [
  ['dense', '?lod=0'],
  ['reduced', '?reduced'],
  ['adaptive', '?adaptive'],
]) {
  test('isolate ' + name, async ({ page, browser }) => {
    test.skip(!process.env.CV_COMPARE)
    test.setTimeout(150000)
    const report = await capture(page, browser, name, query)
    expect(report.terrain.reach).toBe(4096)
    expect(report.lod).toBe(name !== 'dense')
    const scales = report.rows[0].samples.map((s) => s.scale)
    expect(scales.every((scale, i) => i === 0 || scale <= scales[i - 1])).toBe(true)
    if (name === 'reduced') expect(new Set(scales)).toEqual(new Set([0.75]))
    expect(report.width).toBe(1920 * report.rows[2].samples.at(-1).scale)
  })
}

// Benchmark opt-in. Keep ordinary presentation and high-resolution timestamps
// separate, with no browser flags to remove vsync or synthesize frames.
for (const isolated of [false, true]) {
  const mode = isolated ? 'isolated' : 'ordinary'
  test('horizon tiers ' + mode, async ({ context, browser }) => {
    test.skip(!edge || !process.env.CV_TIERS)
    test.setTimeout(240000)
    const tiers = []
    let sha
    for (const radius of [0, 256, 512, 1024]) {
      const page = await context.newPage()
      if (isolated)
        await page.route('**/*', async (route) => {
          if (!route.request().isNavigationRequest()) return route.continue()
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
      const data = await capture(page, browser, mode + '-' + radius, '?radius=' + radius)
      const { terrain, rows } = data
      sha ??= data.sha
      expect(data.sha).toBe(sha)
      expect(await page.evaluate(() => globalThis.crossOriginIsolated)).toBe(isolated)
      expect(data.radius).toBe(radius)
      expect([data.width, data.height]).toEqual([1920, 1080])
      expect(data.adaptive).toBe(false)
      expect(data.lod).toBe(true)
      const depth = Math.max(256, radius * 16)
      // Independently count tiles overlapping the fixed horizontal field of view.
      let expected = 0
      for (let d = 256; d <= depth; d += 256) expected += 2 * Math.ceil(d / 0.84375 / 256)
      expect(terrain.reach).toBe(depth)
      expect(terrain.planned).toBe(expected)
      expect(terrain.ready).toBe(expected)
      expect(terrain.bytes).toBe(44 * terrain.patches)
      const intervals = rows.flatMap((r) => r.samples.map((s) => s.interval)).sort((a, b) => a - b)
      const p95 = intervals[Math.ceil(0.95 * intervals.length) - 1]
      tiers.push({
        radius,
        ...terrain,
        coverage: terrain.ready / expected,
        missing: expected - terrain.ready,
        peakWasm: Math.max(...rows.map((r) => r.peakWasm)),
        peakBuffers: Math.max(...rows.map((r) => r.peakBuffers)),
        nominalColorAndDepth: 1920 * 1080 * 8,
        phases: rows.map(({ phase, frames, long, mesh, uploaded }) => ({
          phase,
          frames,
          long,
          mesh,
          uploaded,
        })),
        p95,
        // Only absorb binary subtraction error, well below the timestamp resolution.
        meetsDefault: radius === 256 ? p95 <= 16.7 + 1e-8 : null,
      })
      await page.close()
    }
    const result = {
      mode,
      sha,
      tiers,
    }
    writeFileSync('dist/benchmark/hardware/' + mode + '.json', JSON.stringify(result, null, 2))
    expect(tiers.map((t) => t.patches)).toEqual(tiers.map((t) => t.patches).sort((a, b) => a - b))
    console.log(
      mode,
      tiers.map((t) => [t.radius, t.p95, t.meetsDefault]),
    )
  })
}
