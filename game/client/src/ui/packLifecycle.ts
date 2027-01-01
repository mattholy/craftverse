import { enabled, manifest, type Entry } from './packs'

export interface PackEvent {
  event: 'on_init' | 'on_update' | 'on_uninstall'
  world: string
  id: string
  kind: 'mod' | 'resource' | 'shader'
  version: string
  previous?: string
}

// Mixed packages share a version, but enabling a theme must never initialize
// its mod. Only the committed bindings matter, not the order of UI actions.
function bindings(world: string, entries: Entry[]) {
  const result = new Map<string, Omit<PackEvent, 'event'>>()
  for (const entry of entries) {
    const { id, version } = manifest(entry.files)
    const add = (kind: PackEvent['kind']) =>
      result.set(id + ':' + kind, { world, id, version, kind })
    if (enabled(entry, 'mods', world)) add('mod')
    if (enabled(entry, 'textures', world)) {
      if (entry.files['ui/theme.json']) add('resource')
      if (entry.files.source?.['resources/effects.json']) add('shader')
    }
  }
  return result
}

export function packChanges(world: string, before: Entry[], after: Entry[]) {
  const old = bindings(world, before)
  const next = bindings(world, after)
  const changes: PackEvent[] = []
  for (const [key, value] of old) {
    if (!next.has(key)) changes.push({ ...value, event: 'on_uninstall' })
  }
  for (const [key, value] of next) {
    const previous = old.get(key)?.version
    if (!previous) changes.push({ ...value, event: 'on_init' })
    else if (previous !== value.version) changes.push({ ...value, previous, event: 'on_update' })
  }
  return changes
}

// Host notifications only. No package code, player data, or authority crosses
// this boundary. Called after the save and the library have both succeeded.
export function notifyPackChanges(changes: PackEvent[]) {
  for (const detail of changes) {
    window.dispatchEvent(new CustomEvent('cv-pack-lifecycle', { detail: Object.freeze(detail) }))
  }
}
