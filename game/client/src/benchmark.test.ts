import { expect, test } from 'vitest'
import { percentiles, summarize, Resolution } from './benchmark'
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
      scale: 1,
    })),
  )
  expect(row.long).toBe(67)
  expect(row.mesh.p50).toBe(2)
  expect(row.uploaded).toBe(1600)
  expect(row.samples[0]?.interval).toBe(100)
})
test('resolution resists jitter and only retries an overloaded size on a new workload', () => {
  const control = new Resolution()
  for (let i = 0; i < 600; i++) control.observe(i % 2 ? 16 : 25)
  expect(control.scale).toBe(1)
  for (let i = 0; i < 180; i++) control.observe(control.scale === 1 ? 33 : 16)
  expect(control.scale).toBe(0.75)
  control.changeLoad()
  for (let i = 0; i < 45; i++) control.observe(16)
  expect(control.scale).toBe(1)
  for (let i = 0; i < 600; i++) control.observe(45)
  expect(control.scale).toBe(0.5)
})

import { FrameStats } from './frameStats'
test('display callbacks and real frames have independent counters across pauses', () => {
  const meter = new FrameStats()
  meter.reset(100)
  meter.display()
  meter.submit(200)
  meter.display()
  meter.submit(300)
  meter.display()
  meter.display()
  expect(meter.submit(1100)).toEqual({ display: 4, render: 3, p95: 800, p99: 800 })
  meter.reset(9000)
  expect(meter.submit(10000)?.p99).toBeNull()
})
