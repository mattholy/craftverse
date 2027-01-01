import type { Slot, Status } from './panel'

type Selection = Pick<Slot, 'profile' | 'mods'>
type Pin = Status['mods'][number]

export type VisualKind = 'resources' | 'shaders'

// The host overlays resources from first to last. The panel always shows
// the winning resource first. Only cross this boundary with a fresh copy.
export function packOrder(kind: VisualKind | 'mods', ids: string[]) {
  return kind === 'resources' ? [...ids].reverse() : [...ids]
}

// Profiles remain a launcher and save-file detail. The base game is implicit,
// and a standalone game is selectable by its package ID alongside other mods.
function base(status: Status) {
  return (
    status.profiles.find((p) => p.id === 'default') ??
    status.profiles.find((p) => p.id === status.defaultProfile) ??
    status.profiles[0]
  )
}

function extras(status: Status, profile: string) {
  const builtIn = new Set(base(status)?.packages.map((p) => p.id))
  return (
    status.profiles.find((p) => p.id === profile)?.packages.filter((p) => !builtIn.has(p.id)) ?? []
  )
}

export function modList(status: Status) {
  const pins = new Map<string, Pin>()
  for (const profile of status.profiles) {
    for (const pack of extras(status, profile.id)) pins.set(pack.id, pack)
  }
  for (const pack of status.mods) pins.set(pack.id, pack)
  return [...pins.values()]
}

export function modOptions(status: Status) {
  return modList(status).map((p) => ({ value: p.id, label: p.id + ' · ' + p.version }))
}

export function selectedMods(status: Status, selection: Selection) {
  return [...extras(status, selection.profile).map((p) => p.id), ...selection.mods]
}

export function resolveMods(
  status: Status,
  values: string[],
  preferred?: Selection,
): Selection | undefined {
  const wanted = new Set(values)
  if (wanted.size !== values.length) return
  if (preferred && status.profiles.some((p) => p.id === preferred.profile)) {
    const before = selectedMods(status, preferred)
    if (before.length === values.length && before.every((id, i) => id === values[i]))
      return { profile: preferred.profile, mods: [...preferred.mods] }
  }
  const addons = new Set(status.mods.map((m) => m.id))
  const primary = base(status)
  if (!primary) return
  for (const profile of [primary, ...status.profiles.filter((p) => p !== primary)]) {
    const included = extras(status, profile.id).map((p) => p.id)
    if (!included.every((id) => wanted.has(id))) continue
    const mods = values.filter((id) => !included.includes(id))
    if (mods.every((id) => addons.has(id))) return { profile: profile.id, mods }
  }
}

export function importedMods(status: Status, packages: { namespace: string; digest: string }[]) {
  const available = modList(status)
  return packages
    .filter(({ namespace, digest }) =>
      available.some((p) => p.id === namespace && p.digest === digest),
    )
    .map((p) => p.namespace)
}
