import { expect, test } from 'vitest'
import { percentiles, summarize } from './benchmark'
test('nearest rank keeps stalls and separates frames without a mesh job', () => {
  const times = Array.from({ length: 100 }, (_, i) => 100 - i)
  expect(percentiles(times)).toEqual({ p50: 50, p95: 95, p99: 99 })
  const row = summarize(
    'still',
    times.map((interval) => ({
      interval,
      mesh: interval === 1 ? 2 : null,
      uploaded: 16,
      cpu: 1,
      faces: 6,
      wasm: 1024,
      gpuBuffers: 264,
    })),
  )
  expect(row.long).toBe(67)
  expect(row.mesh.p50).toBe(2)
  expect(row.uploaded).toBe(1600)
  expect(row.samples[0]?.interval).toBe(100)
})
