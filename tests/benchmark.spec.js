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
      })
      device.addEventListener('uncapturederror', (e) => stats.errors.push(e.error.message))
      const submit = device.queue.submit.bind(device.queue)
      device.queue.submit = (...args) => {
        stats.submits++
        return submit(...args)
      }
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
  expect(failures).toEqual([])
  expect(adapter.errors).toEqual([])
  expect(adapter.submits).toBeGreaterThan(360)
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
