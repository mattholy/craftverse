import { pinned } from './pins'
import { capacity } from './quota'
import type { World } from './worlds'

export interface Revision {
  revision: number
  lock?: string
  recipe: string
  records: Record<string, string>
}
export const empty = (): Revision => ({ revision: 0, recipe: '', records: {} })
export const fileName = (id: string) => 'craftverse-' + id + '.json'
const recordPrefix = (id: string) => 'craftverse-' + id + '-'
export const recordName = (id: string, hash: string) => recordPrefix(id) + hash + '.dat'
export const maxBytes = 16 * 1024 * 1024

export function manifest({ id, name, seed, mode, night }: World, save?: Revision) {
  return JSON.stringify({ version: save ? 2 : 1, id, name, seed, mode, night, save })
}

export async function digest(value: string) {
  const bytes = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(value))
  return Array.from(new Uint8Array(bytes), (n) => n.toString(16).padStart(2, '0')).join('')
}

export async function read(dir: FileSystemDirectoryHandle, name: string) {
  const file = await (await dir.getFileHandle(name)).getFile()
  if (file.size > maxBytes) throw new Error('cv:worldRead')
  return file.text()
}

export async function write(dir: FileSystemDirectoryHandle, name: string, text: string) {
  if (new Blob([text]).size > maxBytes) throw new Error()
  const stream = await (await dir.getFileHandle(name, { create: true })).createWritable()
  try {
    await stream.write(text)
    await stream.close()
  } catch (e) {
    await stream.abort().catch(() => {})
    throw e
  }
}

export async function snapshot(dir: FileSystemDirectoryHandle, world: World) {
  const file = await (await dir.getFileHandle(fileName(world.id))).getFile()
  if (file.size > maxBytes) throw new Error('cv:worldRead')
  return { save: parseSave(await file.text(), world), savedAt: file.lastModified }
}
export async function openSave(dir: FileSystemDirectoryHandle, world: World) {
  return (await snapshot(dir, world)).save
}
export function parseSave(raw: string, world: World) {
  if (raw === manifest(world)) return empty()
  const { save } = JSON.parse(raw) as { save: Revision }
  if (
    raw !== manifest(world, save) ||
    !Number.isSafeInteger(save.revision) ||
    save.revision < 1 ||
    typeof save.recipe !== 'string' ||
    !save.recipe ||
    !save.records ||
    Array.isArray(save.records) ||
    Object.keys(save).some((k) => !['revision', 'recipe', 'records', 'lock'].includes(k)) ||
    typeof save.records !== 'object' ||
    Object.entries(save.records).some(
      ([key, hash]) =>
        !/^(realm|simulation|surface\/-?\d+\/-?\d+(?:\/[a-z][a-z0-9_]*:world:[a-z][a-z0-9_]*)?|player\/[a-zA-Z0-9_-]{43})$/.test(
          key,
        ) ||
        typeof hash !== 'string' ||
        !/^[0-9a-f]{64}$/.test(hash),
    )
  )
    throw new Error('cv:worldRead')
  pinned(save.lock)
  return save
}

export async function readRecord(
  dir: FileSystemDirectoryHandle,
  id: string,
  key: string,
  hash: string,
) {
  const value = await read(dir, recordName(id, hash))
  if ((await digest(JSON.stringify([id, key, value]))) !== hash) throw new Error('cv:worldRead')
  return value
}

export interface Batch {
  dir: FileSystemDirectoryHandle
  world: World
  base: Revision
  lock?: string
  recipe: string
  changes: Record<string, string>
}

// Write immutable records first. The old manifest continues to refer to complete
// files until close() publishes the new one. Serialize competing commits per ID.
export async function commit({ dir, world, base, recipe, lock, changes }: Batch) {
  if (world.folder) throw new Error('cv:worldWrite')
  const { id } = world
  return navigator.locks.request(fileName(id), async () => {
    const current = await openSave(dir, world)
    if (
      current.revision !== base.revision ||
      current.recipe !== base.recipe ||
      current.lock !== base.lock ||
      (current.lock !== undefined &&
        (current.recipe !== recipe || (lock !== undefined && current.lock !== lock))) ||
      (current.revision && !lock && current.recipe !== recipe)
    )
      throw new Error()
    if (!world.folder) await capacity(new Blob(Object.values(changes)).size)
    const records = { ...current.records }

    for (const [key, value] of Object.entries(changes)) {
      const hash = await digest(JSON.stringify([id, key, value]))
      if (hash === records[key]) continue

      await write(dir, recordName(id, hash), value)
      await readRecord(dir, id, key, hash)
      records[key] = hash
    }
    const next = {
      ...current,
      revision: base.revision + 1,
      recipe,
      lock: lock ?? current.lock,
      records,
    }
    const header = manifest(world, next)
    parseSave(header, world)
    await publishRevision(dir, world, current, header)
    return next
  })
}

// The head is replaced only by close() on a separate writable stream. Never
// promote a staged candidate during startup, even if all its records exist.
export async function publishRevision(
  dir: FileSystemDirectoryHandle,
  world: World,
  current: Revision,
  header: string,
) {
  const head = fileName(world.id)
  const pending = head + '.pending'
  const previous = manifest(world, current.revision ? current : undefined)
  const backup = point(world, current.revision)
  // Keep the original publication time, not the time of the subsequent save.
  // Recovery metadata is local and never changes the portable manifest.
  const file = await (await dir.getFileHandle(head)).getFile()
  const copy = JSON.stringify({ savedAt: file.lastModified, head: JSON.parse(previous) })
  await write(dir, backup, copy)
  if ((await read(dir, backup)) !== copy) throw new Error('cv:worldWrite')
  await write(dir, pending, header)
  if ((await read(dir, pending)) !== header || (await read(dir, head)) !== previous)
    throw new Error('cv:worldWrite')
  await write(dir, head, header)
  await dir.removeEntry(pending).catch(() => {})
  // Only garbage-collect after publication. A failed cleanup cannot undo a save.
  await prune(dir, world, parseSave(header, world)).catch(() => {})
}
export const retention = 3
const point = (world: World, n: number) => fileName(world.id) + '.rev-' + n
async function recoveryPoint(dir: FileSystemDirectoryHandle, world: World, n: number) {
  const file = await (await dir.getFileHandle(point(world, n))).getFile()
  if (file.size > maxBytes) throw new Error('cv:worldRead')
  const raw = await file.text()
  const data = JSON.parse(raw)
  // Older recovery points contain just a manifest.
  const legacy = data.head === undefined
  const save = parseSave(legacy ? raw : JSON.stringify(data.head), world)
  const savedAt = legacy ? file.lastModified : data.savedAt
  if (
    save.revision !== n ||
    !Number.isSafeInteger(savedAt) ||
    !Number.isFinite(new Date(savedAt).getTime())
  )
    throw new Error('cv:worldRead')
  return { save, savedAt: savedAt as number, approximate: legacy }
}
export async function history(dir: FileSystemDirectoryHandle, world: World, current: Revision) {
  const result = []
  for (let n = current.revision - 1; n >= Math.max(0, current.revision - retention); n--) {
    try {
      result.push(await recoveryPoint(dir, world, n))
    } catch {
      /* A missing point must not hide other backups. */
    }
  }
  return result
}
async function prune(dir: FileSystemDirectoryHandle, world: World, current: Revision) {
  const expired = current.revision - retention - 1
  if (expired < 0) return
  const { save: old } = await recoveryPoint(dir, world, expired)
  const keep = await history(dir, world, current)
  if (keep.length !== retention) return
  const live = new Set(
    [current, ...keep.map((p) => p.save)].flatMap((s) => Object.values(s.records)),
  )
  await dir.removeEntry(point(world, expired))
  for (const hash of Object.values(old.records))
    if (!live.has(hash)) await dir.removeEntry(recordName(world.id, hash))
}
export async function rollback(dir: FileSystemDirectoryHandle, world: World, n: number) {
  if (world.folder) throw new Error('cv:worldWrite')
  return navigator.locks.request(fileName(world.id), async () => {
    const current = await openSave(dir, world)
    const old = (await history(dir, world, current)).find((r) => r.save.revision === n)?.save
    if (!old || (n && old.recipe !== current.recipe)) throw new Error('cv:worldRead')
    for (const [key, hash] of Object.entries(old.records))
      await readRecord(dir, world.id, key, hash)
    const header = manifest(world, {
      ...old,
      revision: current.revision + 1,
      recipe: current.recipe,
      lock: n ? old.lock : current.lock,
      records: old.records,
    })
    parseSave(header, world)
    await publishRevision(dir, world, current, header)
  })
}

// Called under the play, catalog and manifest locks. Include orphaned records
// from interrupted saves, but never remove arbitrary files sharing a prefix.
export async function deleteSave(dir: FileSystemDirectoryHandle, world: World) {
  if (world.folder) throw new Error('cv:worldWrite')
  const head = fileName(world.id)
  const backup = head + '.rev-'
  const record = recordPrefix(world.id)
  const files = []
  for await (const name of dir.keys()) {
    if (
      name === head + '.pending' ||
      (name.startsWith(backup) && /^\d+$/.test(name.slice(backup.length))) ||
      (name.startsWith(record) && /^[a-f0-9]{64}\.dat$/.test(name.slice(record.length)))
    )
      files.push(name)
  }
  // Remove the authoritative manifest first. If that fails, the save is intact.
  try {
    await dir.removeEntry(head)
  } catch {
    throw new Error('cv:worldWrite')
  }
  let incomplete = false
  for (const name of files) {
    try {
      await dir.removeEntry(name)
    } catch {
      incomplete = true
    }
  }
  return !incomplete
}
