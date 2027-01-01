import { availableName, nameKey, validSeed } from './world-input'
import {
  digest,
  deleteSave,
  readRecord,
  recordName,
  write,
  manifest,
  empty,
  publishRevision,
  snapshot,
  fileName,
  parseSave,
  read,
} from './storage'
import { catalog } from './catalog'
import { forgetVisit } from './identity/visits'
import { forgetContent, manifest as packManifest, updateLibrary, type Entry } from './ui/packs'
import { notifyPackChanges, packChanges } from './ui/packLifecycle'
import { changeMode, publishWithPacks, type PackDraft } from './worldEditor'
export interface World {
  id: string
  name: string
  seed: string
  mode: 'creative' | 'survival'
  night: boolean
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

// Rebuild the index from site saves only. Legacy directory handles are never opened.
// Reconcile under the same lock as creation to avoid adopting a pending file.
export async function listWorlds() {
  return navigator.locks.request(catalogLock, async () => {
    const worlds = new Map<string, World>()
    const dir = await navigator.storage.getDirectory()
    const revisions = new Map<string, number>()
    let skipped = 0
    for await (const file of dir.keys()) {
      if (!file.startsWith('craftverse-') || !file.endsWith('.json')) continue
      try {
        const raw = await read(dir, file)
        const { id, name, seed, mode, night } = JSON.parse(raw)
        const world = { id, name, seed, mode, night }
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
    return { list, skipped, revisions }
  })
}

export async function create(world: World, packs?: PackDraft) {
  return navigator.locks.request(catalogLock, async () => {
    // The list was reconciled on entry. Read it again inside the lock to include
    // any worlds created in another tab while the form was open.
    const indexed = await catalog<World[]>('worlds', 'readonly', (store) => store.getAll())
    const next = { ...world, name: availableName(world.name, indexed) }
    if (!valid(next)) throw new Error('cv:worldWrite')
    await publishWithPacks(next, empty(), packs, () => add(next))
    return next
  })
}

export async function configureWorld(
  world: World,
  revision: number,
  changes: Pick<World, 'name' | 'mode'>,
  packs?: PackDraft,
) {
  return exclusive(world, async () => {
    const { dir, save } = await readWorld(world)
    if (save.revision !== revision) throw new Error('cv:worldChanged')
    const indexed = await catalog<World[]>('worlds', 'readonly', (s) => s.getAll())
    const name = availableName(
      changes.name,
      indexed.filter((w) => w.id !== world.id),
    )
    // The original seed and initial clock are immutable even if a caller
    // submits additional fields.
    const next = { ...world, name, mode: changes.mode }
    if (!valid(next)) throw new Error('cv:worldWrite')
    if (
      name === world.name &&
      next.mode === world.mode &&
      (!packs || JSON.stringify(packs.entries) === packs.initial)
    )
      return world
    const staged = await changeMode(dir, world, next, save)
    const header = manifest(
      next,
      save.revision ? { ...staged, revision: save.revision + 1 } : undefined,
    )
    await publishWithPacks(next, staged, packs, () =>
      publishRevision(dir, world, save, header, next),
    )
    // OPFS is authoritative. The caller always refreshes the index on return.
    await catalog('worlds', 'readwrite', (s) => {
      s.delete(key(world))
      return s.add(next, key(next))
    }).catch(() => {})
    return next
  })
}
async function add(world: World) {
  const folder = await navigator.storage.getDirectory()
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
    const dir = await navigator.storage.getDirectory()
    return { dir, ...(await snapshot(dir, world)) }
  } catch {
    throw new Error('cv:worldRead')
  }
}

// Web Locks releases the lease even when a tab disappears without pagehide.
export function occupy(world: Pick<World, 'id'>, signal: AbortSignal) {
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

// Uninstall covers every version. Acquire affected worlds before the library,
// in the same order as the editor, and recheck the confirmed selection.
export async function uninstallPack(id: string, expected: Entry[]) {
  const affected = [
    ...new Set(expected.flatMap((e) => [...e.worlds, ...(e.textures ?? [])])),
  ].sort()
  const lease = new AbortController()
  try {
    for (const world of affected) await occupy({ id: world }, lease.signal)
    const changes = affected.flatMap((world) => packChanges(world, expected, []))
    const result = await updateLibrary((items) => {
      const group = items.filter((e) => packManifest(e.files).id === id)
      if (!group.length || JSON.stringify(group) !== JSON.stringify(expected))
        throw new Error('cv:worldChanged')
      items.splice(0, items.length, ...items.filter((e) => packManifest(e.files).id !== id))
    })
    notifyPackChanges(changes)
    return result
  } finally {
    lease.abort()
  }
}

export async function assertLocation(world: World) {
  const current = await catalog<World | undefined>('worlds', 'readonly', (s) => s.get(key(world)))
  if (current?.id !== world.id) throw new Error('cv:worldRead')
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
    const { dir, save } = await readWorld(world)
    if (save.revision !== revision) throw new Error('cv:worldChanged')
    let incomplete = !(await deleteSave(dir, world))
    try {
      forgetVisit({ world: world.id })
      await forgetContent(world.id)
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
