// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { TerrainPool, workerCount } from './pool'
it('reserves a logical core and honours device and host caps', () => {
  expect([1, 2, 4, 32, NaN].map((n) => workerCount(n))).toEqual([0, 1, 3, 8, 0])
  expect(workerCount(16, 2)).toBe(2)
  expect(workerCount(4, 0)).toBe(0)
})
it('rejects overflow instead of accumulating promises and aborts waiting fallback work', async () => {
  const module = new WebAssembly.Module(new Uint8Array([0, 97, 115, 109, 1, 0, 0, 0]))
  const pool = new TerrainPool(module, 0)
  const job = {
    instance: 'craftverse:world:overworld',
    seed: 42n,
    x: 0n,
    y: 0n,
    z: 0n,
    kind: 'section' as const,
  }
  const first = pool.run(job)
  await expect(pool.run(job)).rejects.toThrow('cv:busy')
  pool.close()
  await expect(first).rejects.toMatchObject({ name: 'AbortError' })
  await expect(pool.run(job)).rejects.toThrow('cv:closed')
})
