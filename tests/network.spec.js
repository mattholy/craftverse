import { test, expect } from '@playwright/test'
import { execFileSync } from 'node:child_process'
import { wasmExample } from '../scripts/wasm-example.mjs'

test('browser host agrees with the native command replay on both adapters', async ({ page }) => {
  test.setTimeout(180000)
  const bytes = wasmExample('craftverse-engine', 'network_probe')
  const native = execFileSync('cargo', [
    'run',
    '--locked',
    '--release',
    '-q',
    '-p',
    'craftverse-engine',
    '--example',
    'network_probe',
  ])
  await page.route('**/network.wasm', (route) =>
    route.fulfill({ contentType: 'application/wasm', body: bytes }),
  )
  await page.route('**/network.html', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<title>Probe</title>' }),
  )
  await page.goto('./network.html')
  const trace = await page.evaluate(async () => {
    const {
      instance: { exports: api },
    } = await WebAssembly.instantiateStreaming(fetch('./network.wasm'))
    const offset = api.trace_ptr()
    api.check()
    return Array.from(new Uint8Array(api.memory.buffer, offset, api.trace_len()))
  })
  expect(trace).toEqual(Array.from(native))
})
