import { fileName, digest, parseSave, manifest, readRecord, type Revision } from './storage'
import { isPackageId } from './contentId'
import type { Play } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'
import { regionData, validatePlayer } from './checkpoint'
import type { World } from './worlds'

function frame(value: string) {
  const body = new TextEncoder().encode(value)
  const bytes = new Uint8Array(body.length + 4)
  new DataView(bytes.buffer).setUint32(0, body.length)
  bytes.set(body, 4)
  return bytes
}
export type Mode = 'migration' | 'share'
import { openPlay } from './games'
import { pinned, portableLabel, type Dependency } from './pins'
export type { Dependency } from './pins'

export async function references(dir: FileSystemDirectoryHandle, world: World, save: Revision) {
  const pins = pinned(save.lock)
  if (!save.records.realm) return pins
  const required = dependencies(await readRecord(dir, world.id, 'realm', save.records.realm))
  if (!save.lock) return required
  for (const dep of required) {
    const pin = pins.find((item) => item.namespace === dep.namespace)
    if (
      !pin ||
      pin.version !== dep.version ||
      pin.digest !== dep.digest ||
      (dep.source && pin.source !== dep.source)
    )
      throw new Error('cv:dependency')
  }
  return pins
}
export function dependencies(value: string): Dependency[] {
  const bytes = Uint8Array.from(atob(value), (c) => c.charCodeAt(0))
  const doc = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes.subarray(24)))
  const sources = new Map<string, string>()
  for (const { owner } of doc.mods ?? []) {
    if (!isPackageId(owner.id) || !portableLabel(owner.source)) throw new Error('cv:worldRead')
    sources.set(owner.id, owner.source)
  }
  return doc.manifest.extensions.map(({ namespace, version, digest }: Dependency) => {
    if (
      !isPackageId(namespace) ||
      ![version, digest].every((s) => typeof s === 'string' && /^[a-zA-Z0-9_.:+-]+$/.test(s))
    )
      throw new Error('cv:worldRead')
    return { namespace, version, digest, source: sources.get(namespace) }
  })
}

// Only the manifest schema crosses the boundary, never handles, profiles,
// credentials or other site databases. Keep the engine archive byte-for-byte.
export async function envelope(world: World, save: Revision, mode: Mode, packages: Dependency[]) {
  const head = manifest(world, save.revision ? save : undefined)
  parseSave(head, world)
  const keys = Object.keys(save.records)
  const preview = {
    name: world.name,
    seed: world.seed,
    regions: keys.filter((k) => k.startsWith('surface/')).length,
    players: keys.filter((k) => k.startsWith('player/')).length,
  }
  const body = { format: 'CVWORLD/1', mode, head, preview, packages }
  return JSON.stringify({ ...body, checksum: await digest(JSON.stringify(body)) })
}
export function contents(save: Revision, mode: Mode) {
  const entries = Object.entries(save.records).filter(
    ([key]) => mode === 'migration' || !key.startsWith('player/'),
  )
  return { ...save, records: Object.fromEntries(entries) }
}
export function remap(host: Play, source: string, target: string, text: string) {
  const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
  const result = host.transfer_realm(source, target, host.package_lock(), bytes)
  if (!result) throw new Error('cv:reference')
  if (source === target) return text
  let raw = ''
  for (let i = 0; i < result.length; i += 8192)
    raw += String.fromCharCode(...result.subarray(i, i + 8192))
  return btoa(raw)
}
export async function* frames(
  dir: FileSystemDirectoryHandle,
  world: World,
  save: Revision,
  mode: Mode = 'migration',
  targetId = mode === 'migration' ? world.id : crypto.randomUUID(),
  signal = new AbortController().signal,
) {
  save = contents(save, mode)
  const packages = await references(dir, world, save)
  let transferred: string | undefined
  let simulation: string | undefined
  const gpu = await import('./generated/gpu.js')
  await gpu.default({ module_or_path: url })
  const host = await openPlay(gpu, world, save)
  const records: Record<string, string> = {}
  try {
    for (const [key, hash] of Object.entries(save.records)) {
      signal.throwIfAborted()
      let text = await readRecord(dir, world.id, key, hash)
      if (key === 'realm') text = transferred = remap(host, world.id, targetId, text)
      if (key.startsWith('player/')) validatePlayer(host, JSON.parse(text), save.lock === undefined)
      else if (key !== 'realm' && !host.inspect_region(key, regionData(host, save, text)))
        throw new Error('cv:worldRead')
      if (mode === 'share' && key === 'simulation') {
        simulation = host.shared_simulation(text)
        if (!simulation) throw new Error('cv:worldRead')
        text = simulation
      }
      records[key] =
        targetId === world.id && mode === 'migration'
          ? hash
          : await digest(JSON.stringify([targetId, key, text]))
    }
  } finally {
    host.free()
  }
  yield frame(await envelope({ ...world, id: targetId }, { ...save, records }, mode, packages))
  for (const [key, hash] of Object.entries(save.records)) {
    signal.throwIfAborted()
    yield frame(
      key === 'realm'
        ? transferred!
        : key === 'simulation' && simulation
          ? simulation
          : await readRecord(dir, world.id, key, hash),
    )
  }
}

export async function pipeFrames(
  source: AsyncIterable<Uint8Array<ArrayBuffer>>,
  stream: FileSystemWritableFileStream,
  signal: AbortSignal,
  progress: (n: number) => void,
) {
  let done = 0
  try {
    for await (const bytes of source) {
      signal.throwIfAborted()
      await stream.write(bytes)
      progress(++done)
    }
    signal.throwIfAborted()
    await stream.close()
  } catch (e) {
    await stream.abort().catch(() => {})
    throw e
  }
}
export async function rescue(
  dir: FileSystemDirectoryHandle,
  world: World,
  save: Revision,
  signal = new AbortController().signal,
  progress: (n: number) => void = () => {},
  mode: Mode = 'migration',
) {
  const picker = (
    window as Window & {
      showSaveFilePicker?: (opts: { suggestedName: string }) => Promise<FileSystemFileHandle>
    }
  ).showSaveFilePicker
  const targetId = mode === 'migration' ? world.id : crypto.randomUUID()
  const suggestedName = targetId + '.cvworld'
  const handle = picker ? await picker.call(window, { suggestedName }) : undefined
  await navigator.locks.request(fileName(world.id), async () => {
    signal.throwIfAborted()
    const source = frames(dir, world, save, mode, targetId, signal)
    if (handle) return pipeFrames(source, await handle.createWritable(), signal, progress)
    // Bounded fallback for browsers without a streaming destination.
    const parts: Uint8Array<ArrayBuffer>[] = []
    let size = 0
    for await (const part of source) {
      signal.throwIfAborted()
      size += part.length
      if (size > 32 * 1024 * 1024) throw new Error('cv:large')
      parts.push(part)
      progress(parts.length)
    }
    const link = document.createElement('a')
    link.href = URL.createObjectURL(new Blob(parts))
    link.download = suggestedName
    link.click()
    window.setTimeout(() => URL.revokeObjectURL(link.href), 60000)
  })
}
