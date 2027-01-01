import { availableName, nameKey, validSeed } from './world-input'
import {
  digest,
  deleteSave,
  readRecord,
  recordName,
  write,
  manifest,
  openSave,
  fileName,
  parseSave,
  read,
} from './storage'
import { catalog } from './catalog'
import { forgetVisit } from './identity/visits'
import { setTrail } from './ui/worldTrail'
export interface World {
  id: string
  name: string
  seed: string
  mode: 'creative' | 'survival'
  night: boolean
  folder?: FileSystemDirectoryHandle
}
const picker = (
  window as Window & {
    showDirectoryPicker?: (options: {
      mode: 'readwrite' | 'read'
    }) => Promise<FileSystemDirectoryHandle>
  }
).showDirectoryPicker
export const pick =
  window.isSecureContext && typeof picker === 'function' ? picker.bind(window) : undefined
type Folder = FileSystemDirectoryHandle & {
  queryPermission?: (options: { mode: 'read' | 'readwrite' }) => Promise<string>
}
export async function permitted(folder: Folder, mode: 'read' | 'readwrite' = 'read') {
  try {
    return !folder.queryPermission || (await folder.queryPermission({ mode })) === 'granted'
  } catch {
    return false
  }
}
export async function root(world: World) {
  if (!world.folder) return navigator.storage.getDirectory()
  if (!(await permitted(world.folder))) throw new Error('cv:permission')
  return world.folder
}
export async function reselect(world: World) {
  const folder = await pick!({ mode: 'read' })
  return navigator.locks.request(catalogLock, async () => {
    const previous = await catalog<World | undefined>('worlds', 'readonly', (s) =>
      s.get(key(world)),
    )
    if (!previous?.folder || previous.id !== world.id) throw new Error('cv:worldRead')
    try {
      await openSave(folder, world)
    } catch {
      throw new Error('cv:wrongFolder')
    }
    await catalog('worlds', 'readwrite', (s) => s.put({ ...world, folder }, key(world)))
  })
}
const catalogLock = 'craftverse-worlds'
const key = (world: World) => nameKey(world.name)
export function valid(world: World) {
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
    typeof world.night === 'boolean'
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
    const revisions = new Map<string, number>()
    let skipped = 0
    for await (const file of dir.keys()) {
      if (!file.startsWith('craftverse-') || !file.endsWith('.json')) continue
      try {
        const raw = await read(dir, file)
        const { id, name, seed, mode, night } = JSON.parse(raw)
        const world = { id, name, seed, mode, night }
        if (worlds.get(key(world))?.id === id) continue
        if (!valid(world) || fileName(id) !== file || worlds.has(key(world))) throw new Error()
        revisions.set(id, parseSave(raw, world).revision)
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
    const blocked = new Set<string>()
    for (const world of list)
      if (world.folder && !(await permitted(world.folder))) blocked.add(world.id)
    return { list, skipped, blocked, revisions }
  })
}

export async function create(world: World) {
  if (world.folder) throw new Error('cv:worldWrite')
  return navigator.locks.request(catalogLock, async () => {
    // The list was reconciled on entry. Read it again inside the lock to include
    // any worlds created in another tab while the form was open.
    const indexed = await catalog<World[]>('worlds', 'readonly', (store) => store.getAll())
    const next = { ...world, name: availableName(world.name, indexed) }
    await add(next)
    return next
  })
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
  } catch (e) {
    if (e instanceof Error && e.message === 'cv:permission') throw e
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
export async function assertLocation(world: World) {
  const current = await catalog<World | undefined>('worlds', 'readonly', (s) => s.get(key(world)))
  if (
    !current ||
    current.id !== world.id ||
    (world.folder
      ? !current.folder || !(await current.folder.isSameEntry(world.folder))
      : current.folder)
  )
    throw new Error('cv:worldRead')
}
export async function exists(dir: FileSystemDirectoryHandle, name: string) {
  try {
    await dir.getFileHandle(name)
    return true
  } catch (e) {
    if (e instanceof DOMException && e.name === 'NotFoundError') return false
    throw e
  }
}
// Use the same lock order for operations that change the indexed location.
async function exclusive<T>(world: World, operation: () => Promise<T>) {
  const lease = new AbortController()
  try {
    await occupy(world, lease.signal)
    return await navigator.locks.request(catalogLock, () =>
      navigator.locks.request(fileName(world.id), async () => {
        await assertLocation(world)
        return operation()
      }),
    )
  } finally {
    lease.abort()
  }
}

export async function removeWorld(world: World, revision?: number) {
  if (!valid(world)) throw new Error('cv:worldRead')
  return exclusive(world, async () => {
    const forget = () => catalog('worlds', 'readwrite', (store) => store.delete(key(world)))
    if (world.folder) {
      await forget()
      return 'removed'
    }
    const { dir, save } = await readWorld(world)
    if (save.revision !== revision) throw new Error('cv:worldChanged')
    let incomplete = !(await deleteSave(dir, world))
    try {
      forgetVisit({ world: world.id })
      setTrail(world.id, false)
    } catch {
      incomplete = true
    }
    // A list refresh also rebuilds the index if IndexedDB becomes unavailable.
    await forget().catch(() => {
      incomplete = true
    })
    return incomplete ? 'incomplete' : 'removed'
  })
}

export async function relocate(world: World) {
  const folder = world.folder ? undefined : await pick!({ mode: 'readwrite' })
  const target = folder ?? (await navigator.storage.getDirectory())
  await exclusive(world, async () => {
    const { dir, save } = await readWorld(world)
    const name = fileName(world.id)
    const expected = manifest(world, save.revision ? save : undefined)
    const present = await exists(target, name)
    if (present && (await read(target, name)) !== expected) throw new Error('cv:conflict')
    for (const [key, hash] of Object.entries(save.records)) {
      const text = await readRecord(dir, world.id, key, hash)
      const record = recordName(world.id, hash)
      if (!(await exists(target, record))) await write(target, record, text)
      await readRecord(target, world.id, key, hash)
    }
    if ((await read(dir, name)) !== expected) throw new Error('cv:worldRead')
    if (!present) await write(target, name, expected)
    if ((await read(target, name)) !== expected) throw new Error('cv:worldWrite')
    await catalog('worlds', 'readwrite', (s) => s.put({ ...world, folder }, key(world)))
  })
}

// Directory handles are not a cross-origin mutex. Never edit an attached
// manifest in place. A directory contains one world for unambiguous attachment.
export async function attach() {
  const folder = await pick!({ mode: 'read' })
  const files: string[] = []
  for await (const name of folder.keys())
    if (/^craftverse-[a-f0-9-]+\.json$/.test(name)) files.push(name)
  if (files.length !== 1) throw new Error('cv:wrongFolder')
  const raw = await read(folder, files[0]!)
  const { id, name, seed, mode, night } = JSON.parse(raw)
  const world = { id, name, seed, mode, night, folder }
  if (!valid(world) || files[0] !== fileName(id)) throw new Error('cv:wrongFolder')
  parseSave(raw, world)
  await navigator.locks.request(catalogLock, async () => {
    const worlds = await catalog<World[]>('worlds', 'readonly', (s) => s.getAll())
    if (worlds.some((w) => w.id === id || key(world) === key(w))) throw new Error('cv:conflict')
    await catalog('worlds', 'readwrite', (s) => s.add(world, key(world)))
  })
}
export async function install(
  world: World,
  save: import('./storage').Revision,
  records: AsyncIterable<[string, string]>,
) {
  return navigator.locks.request(catalogLock, async () => {
    const dir = await navigator.storage.getDirectory()
    const file = fileName(world.id)
    const indexed = await catalog<World[]>('worlds', 'readonly', (s) => s.getAll())
    if (indexed.some((w) => w.id === world.id) || (await exists(dir, file)))
      throw new Error('cv:conflict')
    const original = world.name
    for (let n = 2; indexed.some((w) => key(w) === key(world)); n++)
      world.name = original.slice(0, 36) + ' (' + n + ')'
    const created: string[] = []
    try {
      for await (const [key, value] of records) {
        const hash = await digest(JSON.stringify([world.id, key, value]))
        const name = recordName(world.id, hash)
        if (!(await exists(dir, name))) {
          created.push(name)
          await write(dir, name, value)
        }
        await readRecord(dir, world.id, key, hash)
        save.records[key] = hash
      }
      const header = manifest(world, save.revision ? save : undefined)
      parseSave(header, world)
      created.push(file)
      await write(dir, file, header)
      if ((await read(dir, file)) !== header) throw new Error('cv:worldWrite')
      await catalog('worlds', 'readwrite', (s) => s.add(world, key(world)))
    } catch (e) {
      for (const name of created.reverse()) await dir.removeEntry(name).catch(() => {})
      throw e
    }
  })
}
