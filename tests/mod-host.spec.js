import { test, expect } from '@playwright/test'
import { wasmExample } from '../scripts/wasm-example.mjs'

test('terminate a stalled host outside the worker and replay the last committed input', async ({
  page,
}) => {
  test.setTimeout(180000)
  const bytes = wasmExample('craftverse-engine', 'mod_probe')
  await page.route('**/probe.wasm', (route) =>
    route.fulfill({ contentType: 'application/wasm', body: bytes }),
  )
  await page.route('**/probe.html', (route) =>
    route.fulfill({ contentType: 'text/html', body: '<title>Probe</title>' }),
  )
  await page.goto('./probe.html')
  const result = await page.evaluate(async () => {
    const module = await WebAssembly.compileStreaming(fetch('./probe.wasm'))
    const source = `
      onmessage = async ({ data }) => {
        const api = (await WebAssembly.instantiate(data.module)).exports
        if (data.stall) {
          postMessage('started')
          api.stall()
        }
        const ptr = api.trace_ptr()
        postMessage(new TextDecoder().decode(new Uint8Array(api.memory.buffer, ptr, api.trace_len())))
      }
    `
    const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }))
    async function run(stall) {
      const worker = new globalThis.Worker(url)
      let watchdog
      try {
        return await new Promise((resolve, reject) => {
          worker.onerror = (event) => reject(new Error(event.message))
          worker.onmessage = ({ data }) => {
            if (data === 'started') watchdog = setTimeout(() => resolve('timeout'), 80)
            else resolve(data)
          }
          worker.postMessage({ module, stall })
        })
      } finally {
        clearTimeout(watchdog)
        worker.terminate()
      }
    }
    try {
      return [await run(false), await run(true), await run(false)]
    } finally {
      URL.revokeObjectURL(url)
    }
  })
  expect(result[0].trim().split('\n')).toEqual([
    '0 Err(FuelLimit) 0',
    '1 Err(GrowthLimit) 0',
    '2 Err(CommandLimit) 0',
    '3 Ok(()) 32',
    '4 32 0',
  ])
  expect(result[1]).toBe('timeout')
  expect(result[2]).toBe(result[0])
})
