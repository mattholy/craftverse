import { manifest, openSave, fileName, parseSave, read } from './storage'
import { catalog } from './catalog'
export interface World {
  id: string
  name: string
  seed: string
  mode: 'creative' | 'survival'
  peak?: boolean
  night: boolean
  folder?: FileSystemDirectoryHandle
}
const picker = (
  window as Window & {
    showDirectoryPicker?: (options: { mode: 'readwrite' }) => Promise<FileSystemDirectoryHandle>
  }
).showDirectoryPicker
export const pick =
  window.isSecureContext && typeof picker === 'function' ? picker.bind(window) : undefined
export function validSeed(value: string) {
  return /^\d{1,20}$/.test(value) && BigInt(value) <= 0xffffffffffffffffn
}
export async function root(world: World) {
  if (!world.folder) return navigator.storage.getDirectory()
  const folder = world.folder as FileSystemDirectoryHandle & {
    requestPermission?: (o: { mode: 'readwrite' }) => Promise<string>
  }
  if (
    folder.requestPermission &&
    (await folder.requestPermission({ mode: 'readwrite' })) !== 'granted'
  )
    throw new Error('cv:worldRead')
  return folder
}
const catalogLock = 'craftverse-worlds'
const key = (world: World) => world.name.normalize('NFKC').toLowerCase()
function valid(world: World) {
  return (
    world &&
    typeof world.id === 'string' &&
    /^[0-9a-f]{8}-(?:[0-9a-f]{4}-){3}[0-9a-f]{12}$/.test(world.id) &&
    typeof world.name === 'string' &&
    world.name.length <= 48 &&
    world.name.trim() === world.name &&
    world.name.length > 0 &&
    typeof world.seed === 'string' &&
    validSeed(world.seed) &&
    (world.mode === 'creative' || world.mode === 'survival') &&
    typeof world.night === 'boolean' &&
    (world.peak === undefined || typeof world.peak === 'boolean')
  )
}

// OPFS is authoritative. Only external directory handles require the old index.
// Reconcile under the same lock as creation to avoid adopting a pending file.
export async function listWorlds() {
  return navigator.locks.request(catalogLock, async () => {
    const indexed = await catalog<World[]>('worlds', 'readonly', (store) => store.getAll())
    const worlds = new Map<string, World>()
    for (const world of indexed) {
      if (valid(world) && world.folder instanceof FileSystemDirectoryHandle)
        worlds.set(key(world), world)
    }
    const dir = await navigator.storage.getDirectory()
    let skipped = 0
    for await (const file of dir.keys()) {
      if (!file.startsWith('craftverse-') || !file.endsWith('.json')) continue
      try {
        const raw = await read(dir, file)
        const { id, name, seed, mode, night, peak } = JSON.parse(raw)
        const world = { id, name, seed, mode, night, peak }
        if (!valid(world) || fileName(id) !== file || worlds.has(key(world))) throw new Error()
        parseSave(raw, world)
        worlds.set(key(world), world)
      } catch {
        skipped++
      }
    }
    const list = await catalog<World[]>('worlds', 'readwrite', (store) => {
      store.clear()
      for (const [name, world] of worlds) store.add(world, name)
      return store.getAll()
    })
    return { list, skipped }
  })
}

export async function create(world: World) {
  return navigator.locks.request(catalogLock, () => add(world))
}
async function add(world: World) {
  const folder = await root(world)
  const file = fileName(world.id)
  const handle = await folder.getFileHandle(file, { create: true })
  try {
    const writer = await handle.createWritable()
    await writer.write(manifest(world))
    await writer.close()
    // IDB add is exclusive even if two tabs submit the same normalized name.
    await catalog('worlds', 'readwrite', (store) => store.add(world, key(world)))
  } catch (e) {
    await folder.removeEntry(file).catch(() => {})
    throw e
  }
}
export async function readWorld(world: World) {
  try {
    const dir = await root(world)
    return { dir, save: await openSave(dir, world) }
  } catch {
    throw new Error('cv:worldRead')
  }
}

// Web Locks releases the lease even when a tab disappears without pagehide.
export function occupy(world: World, signal: AbortSignal) {
  return new Promise<void>((resolve, reject) => {
    navigator.locks
      .request('craftverse-play-' + world.id, { ifAvailable: true }, async (lock) => {
        signal.throwIfAborted()
        if (!lock) throw new Error('cv:occupied')
        await new Promise<void>((release) => {
          signal.addEventListener('abort', () => release(), { once: true })
          resolve()
        })
      })
      .catch(reject)
  })
}
