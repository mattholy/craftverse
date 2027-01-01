import { validatePlayer } from './checkpoint'
import { compareVersions } from '../../../shared/cvpack/manifest'
import { openPlay, presentation } from './games'
import url from './generated/gpu_bg.wasm?url'
import { digest, readRecord, recordName, write, type Revision } from './storage'
import { createUi } from './ui/host'
import { notifyPackChanges, packChanges } from './ui/packLifecycle'
import {
  activeContent,
  activeResources,
  enabled,
  hasSection,
  library,
  libraryKey,
  manifest,
  packKey,
  setEnabled,
  type Entry,
  type Section,
} from './ui/packs'
import type { World } from './worlds'

export interface PackDraft {
  initial: string
  entries: Entry[]
}

export interface PackChoice {
  id: string
  versions: Entry[]
  selected: Entry
}

const sections = ['mods', 'textures'] as const

// Sort copies of groups, never the library itself. An existing world keeps
// its enabled version and the renderer retains its default installation order.
export function packChoices(entries: Entry[], world: string): PackChoice[] {
  const groups = new Map<string, Entry[]>()
  for (const entry of entries) {
    const { id } = manifest(entry.files)
    const versions = groups.get(id) ?? []
    versions.push(entry)
    groups.set(id, versions)
  }
  return Array.from(groups, ([id, versions]) => {
    versions.sort((a, b) => compareVersions(manifest(b.files).version, manifest(a.files).version))
    const active = versions.find((entry) => sections.some((kind) => enabled(entry, kind, world)))
    return { id, versions, selected: active ?? versions[0]! }
  })
}

export function supportsSelection(current: Entry, target: Entry, world: string) {
  return sections.every((kind) => !enabled(current, kind, world) || hasSection(target.files, kind))
}

function rankResources(resources: Entry[], world: string) {
  resources.forEach((entry, index) => {
    entry.resourceOrder ??= {}
    entry.resourceOrder[world] = index
  })
}

export function moveResource(entries: Entry[], world: string, entry: Entry, delta: -1 | 1) {
  const resources = activeResources(entries, world)
  const index = resources.indexOf(entry)
  if (index < 0 || !resources[index + delta]) return
  resources.splice(index, 1)
  resources.splice(index + delta, 0, entry)
  rankResources(resources, world)
}

export function chooseVersion(
  entries: Entry[],
  world: string,
  choice: PackChoice,
  version: string,
) {
  const next = choice.versions.find((entry) => manifest(entry.files).version === version)
  if (!next || next === choice.selected || !supportsSelection(choice.selected, next, world)) return
  // Snapshot both toggles before choosePack disables the previous version.
  const active = sections.filter((kind) => enabled(choice.selected, kind, world))
  const stack = active.includes('textures')
    ? activeResources(entries, world).map((entry) => (entry === choice.selected ? next : entry))
    : undefined
  for (const kind of active) choosePack(entries, world, next, kind, true)
  // A revision that introduces a shader may also have displaced another one.
  if (stack)
    rankResources(
      stack.filter((entry) => enabled(entry, 'textures', world)),
      world,
    )
  choice.selected = next
}

export function choosePack(
  entries: Entry[],
  world: string,
  current: Entry,
  kind: Section,
  active: boolean,
) {
  const id = manifest(current.files).id
  const key = packKey(current.files)
  const target = entries.find((e) => packKey(e.files) === key)
  if (!target) throw new Error('cv:worldChanged')
  if (!hasSection(target.files, kind) || enabled(target, kind, world) === active) return
  if (active) {
    const shader = kind === 'textures' && target.files.source?.['resources/effects.json']
    for (const other of entries) {
      if (other === target) continue
      const samePackage = manifest(other.files).id === id
      if (samePackage && enabled(other, 'mods', world)) setEnabled(other, 'mods', world, false)
      // One renderer pass per world. Switching shaders leaves the previous
      // pack's independent mod (and all other worlds) untouched.
      if (
        (samePackage || (shader && other.files.source?.['resources/effects.json'])) &&
        enabled(other, 'textures', world)
      )
        setEnabled(other, 'textures', world, false)
    }
  }
  setEnabled(target, kind, world, active)
  if (kind === 'textures' && active) {
    const others = activeResources(entries, world).filter((entry) => entry !== target)
    rankResources([target, ...others], world)
  }
}

async function preview(world: World, save: Revision) {
  const gpu = await import('./generated/gpu.js')
  await gpu.default({ module_or_path: url })
  return openPlay(gpu, world, save)
}

// Publish world choices under the same library lock used by installation and
// removal. A failed OPFS write must not enable a mod in an unrelated world.
export async function publishWithPacks(
  world: World,
  save: Revision,
  draft: PackDraft | undefined,
  publish: () => Promise<void>,
) {
  if (!draft) return publish()
  const { entries, initial } = draft
  const next = JSON.stringify(entries)
  if (initial === next) return publish()
  return navigator.locks.request(libraryKey, async () => {
    const before = localStorage.getItem(libraryKey)
    const current = library()
    if (JSON.stringify(current) !== initial) throw new Error('cv:worldChanged')
    const { mods } = activeContent(world.id, entries)
    if (mods.length) {
      const host = await preview(world, save)
      try {
        const { problem } = createUi(mods, presentation(host), host.portable_storage())
        if (problem) throw new Error('cv:' + problem.key.split('.')[1])
      } finally {
        host.free()
      }
    }
    const changes = packChanges(world.id, current, entries)
    localStorage.setItem(libraryKey, next)
    try {
      await publish()
    } catch (error) {
      if (before === null) localStorage.removeItem(libraryKey)
      else localStorage.setItem(libraryKey, before)
      throw error
    }
    notifyPackChanges(changes)
  })
}

// Use a separate host for each rule set. Stage immutable player records, then
// publish all their hashes with the new mode in a single world header.
export async function changeMode(
  dir: FileSystemDirectoryHandle,
  from: World,
  target: World,
  save: Revision,
) {
  if (from.mode === target.mode) return save
  if (save.revision && !save.lock) throw new Error('cv:dependency')
  const next = await preview(target, save)
  try {
    const previous = await preview(from, save)
    try {
      const records = { ...save.records }
      for (const [key, hash] of Object.entries(records)) {
        if (!key.startsWith('player/')) continue
        const player = JSON.parse(await readRecord(dir, from.id, key, hash))
        if (!player.backpack || !player.workshop) throw new Error('cv:worldRead')
        validatePlayer(previous, player, false)
        const projection = previous.command(previous.epoch(), '"alternate_mode_checkpoint"')
        if (projection === 'rejected') throw new Error('cv:modeChange')
        const converted = { ...player, ...JSON.parse(projection) }
        validatePlayer(next, converted, false)
        const text = JSON.stringify(converted)
        const value = await digest(JSON.stringify([from.id, key, text]))
        if (value === hash) continue
        await write(dir, recordName(from.id, value), text)
        await readRecord(dir, from.id, key, value)
        records[key] = value
      }
      return { ...save, records }
    } finally {
      previous.free()
    }
  } finally {
    next.free()
  }
}
