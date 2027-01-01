import { contentName } from '../contentId'

export interface Job {
  instance: string
  seed: bigint
  x: bigint
  y: bigint
  z: bigint
  kind: 'section' | 'horizon'
}
interface TerrainExports extends WebAssembly.Exports {
  memory: WebAssembly.Memory
  cv_name(): number
  cv_output(): number
  cv_generate(length: number, seed: bigint, x: bigint, y: bigint, z: bigint, kind: number): number
}

export function generator(module: WebAssembly.Module) {
  const api = new WebAssembly.Instance(module).exports as TerrainExports
  const encoder = new TextEncoder()
  return (job: Job) => {
    const name = encoder.encode(job.instance)
    if (
      !contentName(job.instance, 'world') ||
      name.length > 256 ||
      job.seed !== BigInt.asUintN(64, job.seed) ||
      [job.x, job.y, job.z].some((n) => BigInt.asIntN(64, n) !== n)
    )
      throw new RangeError('cv:request')
    const ptr = api.cv_name()
    new Uint8Array(api.memory.buffer, ptr, name.length).set(name)
    const count = api.cv_generate(
      name.length,
      job.seed,
      job.x,
      job.y,
      job.z,
      job.kind === 'section' ? 0 : 1,
    )
    if (!count) throw new Error('cv:dimension')
    const output = api.cv_output()
    return new Int32Array(api.memory.buffer, output, count).slice()
  }
}
