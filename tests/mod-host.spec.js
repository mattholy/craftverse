import { test, expect } from '@playwright/test'
import { wasmExample } from '../scripts/wasm-example.mjs'

test('terminate a stalled worker and restore its last published world in a new worker', async ({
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
          const size = api.save(83)
          const offset = api.buffer(size)
          postMessage({ checkpoint: new Uint8Array(api.memory.buffer, offset, size).slice() })
          api.stall()
        }
        if (data.checkpoint) {
          const offset = api.buffer(data.checkpoint.length)
          new Uint8Array(api.memory.buffer, offset, data.checkpoint.length).set(data.checkpoint)
          postMessage(api.restore())
          return
        }
        const ptr = api.trace_ptr()
        postMessage(new TextDecoder().decode(new Uint8Array(api.memory.buffer, ptr, api.trace_len())))
      }
    `
    const url = URL.createObjectURL(new Blob([source], { type: 'text/javascript' }))
    async function run(stall, checkpoint) {
      const worker = new globalThis.Worker(url)
      let watchdog
      try {
        return await new Promise((resolve, reject) => {
          worker.onerror = (event) => reject(new Error(event.message))
          worker.onmessage = ({ data }) => {
            if (data.checkpoint) watchdog = setTimeout(() => resolve(data.checkpoint), 80)
            else resolve(data)
          }
          worker.postMessage({ module, stall, checkpoint })
        })
      } finally {
        clearTimeout(watchdog)
        worker.terminate()
      }
    }
    try {
      const checkpoint = await run(true)
      return [await run(false), await run(false, checkpoint)]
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
    'restored 37',
  ])
  expect(result[1]).toBe(83)
})
