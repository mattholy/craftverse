import assert from 'node:assert/strict'
import { writeFileSync } from 'node:fs'

const limits = { bytes: 200000, readyMs: 2000, longestMs: 100 }
function warnings(row) {
  return Object.keys(limits).filter((key) => row[key] > limits[key])
}
export async function measure(browser, url, manifest) {
  const rows = []
  for (let round = 1; round <= 3; round++) {
    const page = await browser.newPage({
      viewport: { width: 1920, height: 1080 },
      deviceScaleFactor: 1,
    })
    await page.addInitScript(() => {
      window.tasks = []
      new PerformanceObserver((list) =>
        window.tasks.push(...list.getEntries().map((t) => t.duration)),
      ).observe({ type: 'longtask' })
      new MutationObserver(() => {
        if (!window.readyTime && document.querySelector('footer[data-state=ready]'))
          window.readyTime = performance.now()
      }).observe(document, { subtree: true, attributes: true, childList: true })
    })
    for (const cache of ['cold', 'warm']) {
      if (cache === 'cold') await page.goto(url)
      else await page.reload()
      await page.waitForFunction(() => window.readyTime > 0, null, { timeout: 10000 })
      const row = await page.evaluate(async () => {
        await new Promise((resolve) =>
          requestAnimationFrame(() => requestAnimationFrame(() => resolve())),
        )
        const entries = ['navigation', 'resource'].flatMap((type) =>
          performance.getEntriesByType(type),
        )
        const gl = document.createElement('canvas').getContext('webgl2')
        const ext = gl?.getExtension('WEBGL_debug_renderer_info')
        return {
          readyMs: window.readyTime,
          wasmMs: performance.getEntriesByName('cv-wasm')[0].duration,
          bytes: entries.reduce((n, e) => n + e.transferSize, 0),
          longestMs: Math.max(0, ...window.tasks),
          tasks: window.tasks,
          renderer: ext ? gl.getParameter(ext.UNMASKED_RENDERER_WEBGL) : 'unknown',
          dpr: devicePixelRatio,
          viewport: [innerWidth, innerHeight],
          secure: isSecureContext,
          isolated: crossOriginIsolated,
          shared: typeof SharedArrayBuffer === 'function',
          worker: typeof Worker === 'function',
        }
      })
      assert.ok(row.worker && row.secure)
      rows.push({ round, cache, ...row, warnings: warnings(row) })
    }
    await page.close()
  }
  for (const key of Object.keys(limits))
    assert.deepEqual(warnings({ [key]: limits[key] + 1 }), [key])
  const report = {
    sha: manifest.sha,
    version: manifest.version,
    browser: browser.version(),
    limits,
    rows,
  }
  writeFileSync('dist/pages/performance.json', JSON.stringify(report, null, 2))
  for (const row of rows)
    if (row.warnings.length) console.warn('::warning::Performance budget ' + row.warnings.join(','))
  console.log(
    'Startup samples',
    rows.map((r) => [r.cache, r.readyMs, r.bytes]),
    rows[0].renderer,
  )
}
