import type { TerrainPool } from './pool'

interface Coordinator extends WebAssembly.Exports {
  memory: WebAssembly.Memory
  cv_abi(): number
  cv_sha_ptr(): number
  cv_sha_len(): number
  cv_build_ptr(): number
  cv_build_len(): number
  cv_begin(x: number, z: number): number
  cv_next(): bigint
  cv_output(): number
  cv_finish(id: bigint): number
}

// Seed 42, looking north from the valley. One lattice point at each end.
export const width = 257
const step = 32
const west = 2560
const north = 4096
export const missing = -2147483648
export function point(index: number) {
  return { x: west + (index % width) * step, z: north + Math.floor(index / width) * step }
}

export class Horizon {
  readonly samples = new Int32Array(width * width).fill(missing)
  readonly total: number
  completed = 0
  covered = 0
  peak = -1
  private api: Coordinator
  constructor(module: WebAssembly.Module) {
    this.api = new WebAssembly.Instance(module).exports as Coordinator
    const api = this.api
    const read = (ptr: number, len: number) =>
      new TextDecoder().decode(new Uint8Array(api.memory.buffer, ptr, len))
    if (
      api.cv_abi?.() !== 4 ||
      read(api.cv_sha_ptr(), api.cv_sha_len()) !== __SHA__ ||
      read(api.cv_build_ptr(), api.cv_build_len()) !== __BUILD__
    )
      throw new Error('cv:terrainVersion')
    this.total = this.api.cv_begin((west + 4096) / 16, (north + 4096) / 16)
    if (!this.total) throw new Error('cv:window')
  }

  async stream(pool: TerrainPool, signal: AbortSignal, dirty: () => void) {
    const api = this.api
    const lane = async () => {
      while (!signal.aborted) {
        const id = api.cv_next()
        if (!id) return
        const ptr = api.cv_output()
        const tile = new Int32Array(api.memory.buffer, ptr, 2)
        const x = tile[0]!,
          z = tile[1]!
        const data = await pool.run({
          instance: 'craftverse:world:overworld',
          seed: 42n,
          kind: 'horizon',
          x: BigInt(x),
          z: BigInt(z),
          y: 0n,
        })
        if (signal.aborted) return
        if (data.length !== 256) throw new Error('cv:tile')
        const out = api.cv_output()
        new Int32Array(api.memory.buffer, out, data.length).set(data)
        if (!api.cv_finish(id)) continue
        for (let i = 0; i < data.length; i++) {
          const u = x * 16 + (i % 16) - west / step
          const v = z * 16 + Math.floor(i / 16) - north / step
          if (u < 0 || v < 0 || u >= width || v >= width) continue
          const at = v * width + u,
            value = data[i]!
          this.samples[at] = value
          this.covered++
          if (
            value !== missing &&
            (this.peak < 0 || height(value) > height(this.samples[this.peak]!))
          )
            this.peak = at
        }
        this.completed++
        dirty()
      }
    }
    await Promise.all(Array.from({ length: pool.capacity }, lane))
    if (!signal.aborted && (this.completed !== this.total || this.covered !== this.samples.length))
      throw new Error('cv:coverage')
  }
}

export function height(code: number) {
  return (code << 16) >> 16
}
