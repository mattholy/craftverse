import { pinned } from './pins'
import url from './generated/gpu_bg.wasm?url'
import official from '../../content/world.json?raw'
import { validatePlayer } from './checkpoint'
import { capacity } from './quota'
import { digest, maxBytes, parseSave } from './storage'
import { remap, dependencies, envelope } from './transfer'
import { install, valid } from './worlds'

function reader(file: Blob) {
  let at = 0
  return {
    end: () => at === file.size,
    async next() {
      if (at + 4 > file.size) throw new Error('cv:archive')
      const n = new DataView(await file.slice(at, at + 4).arrayBuffer()).getUint32(0)
      at += 4
      if (!n || n > maxBytes || at + n > file.size) throw new Error('cv:archive')
      const data = await file.slice(at, at + n).arrayBuffer()
      at += n
      return new TextDecoder('utf-8', { fatal: true }).decode(data)
    },
  }
}
export async function inspect(file: File) {
  const raw = await reader(file).next()
  const { head, mode, packages } = JSON.parse(raw)
  const { id, name, seed, night, mode: game, peak } = JSON.parse(head)
  const world = { id, name, seed, night, mode: game, peak }
  if (!valid(world) || !['migration', 'share'].includes(mode) || !Array.isArray(packages))
    throw new Error('cv:archive')
  const save = parseSave(head, world)
  if ((await envelope(world, save, mode, packages)) !== raw) throw new Error('cv:archive')
  if (packages.length || pinned(save.lock).length) throw new Error('cv:dependency')
  await capacity(file.size)
  return { world, save, mode }
}
export async function importWorld(file: File, migrate: boolean) {
  const { world, save, mode } = await inspect(file)
  if (migrate && mode !== 'migration') throw new Error('cv:archive')
  const target = { ...world, id: migrate ? world.id : crypto.randomUUID() }
  const gpu = await import('./generated/gpu.js')
  await gpu.default({ module_or_path: url })
  const host = gpu.Play.spawn(BigInt(world.seed), world.mode === 'creative', !!world.peak)
  async function* records(check: boolean): AsyncGenerator<[string, string]> {
    const input = reader(file)
    await input.next()
    for (const [key, hash] of Object.entries(save.records)) {
      let value = await input.next()
      if ((await digest(JSON.stringify([world.id, key, value]))) !== hash)
        throw new Error('cv:archive')
      if (key === 'realm') {
        if (dependencies(value).length) throw new Error('cv:dependency')
        const bytes = Uint8Array.from(atob(value), (c) => c.charCodeAt(0))
        if (!host.check_realm(world.id, official, bytes)) throw new Error('cv:reference')
        if (!migrate) value = remap(host, world.id, target.id, value)
      } else if (key.startsWith('player/')) {
        if (mode === 'share') throw new Error('cv:archive')
        if (check) validatePlayer(host, JSON.parse(value))
        if (!migrate) continue
      } else if (check && !host.inspect_region(key, value)) throw new Error('cv:archive')
      yield [key, value]
    }
    if (!input.end()) throw new Error('cv:archive')
  }
  try {
    if (save.revision && host.recipe() !== save.recipe) throw new Error('cv:dependency')
    // Fully validate a read-only File snapshot before creating any local file.
    for await (const entry of records(true)) void entry
    await install(target, { ...save, records: {} }, records(false))
  } finally {
    host.free()
  }
}
