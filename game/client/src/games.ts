import { readActions, type PackAction } from './packActions'
import type { Revision } from './storage'
import { pinned } from './pins'
import type { Play } from './generated/gpu.js'
import { localizedLabels } from './ui/labels'
import { t } from './i18n'

export interface Profile {
  root: string
  roots: Record<string, string>
  packages: {
    manifest: string
    digest: string
    creative?: string
    ui?: string
    zh?: string
    en?: string
    actions?: string
    sounds?: string
    theme?: string
  }[]
}
import { profiles, loaders } from 'virtual:cv-games'
export async function loadProfile(entry: (typeof profiles)[string]): Promise<Profile> {
  const packages = await Promise.all(
    entry.packages.map(async (digest) => {
      const pack = await loaders[digest]!()
      if (pack.digest !== digest) throw new Error('cv:dependency')
      return pack
    }),
  )
  return { ...entry, packages }
}
const sessions = new WeakMap<Play, Profile>()
export async function openPlay(
  gpu: { Play: typeof Play },
  world: { seed: string | number; mode: string },
  save: Revision,
) {
  // Unlocked v12 players have a workshop but no life state. Migrate with the
  // frozen pre-survival rules, then use their exact lock on subsequent opens.
  const name = save.revision
    ? 'p08'
    : (new URLSearchParams(location.search).get('profile') ?? 'default')
  const pins = pinned(save.lock)
  const games = save.lock
    ? Object.values(profiles).filter((game) =>
        pins.every((pin) => game.packages.includes(pin.digest)),
      )
    : Object.hasOwn(profiles, name)
      ? [profiles[name]!]
      : []
  for (const entry of games.sort((a, b) => a.packages.length - b.packages.length)) {
    const game = await loadProfile(entry)
    const host = gpu.Play.open(BigInt(world.seed), world.mode === 'creative', JSON.stringify(game))
    if (!host) continue
    if (
      save.revision &&
      (save.lock !== undefined
        ? save.lock !== host.package_lock() || save.recipe !== host.recipe()
        : save.recipe !== host.legacy_recipe())
    ) {
      host.free()
      continue
    }
    sessions.set(host, game)
    return host
  }
  throw new Error('cv:dependency')
}
export function presentation(host: Play) {
  return packageView(sessions.get(host), JSON.parse(host.package_lock()).packages)
}
export function packageView(
  profile: Profile | undefined,
  selected?: { id: string; digest: string }[],
) {
  if (!profile) throw new Error('cv:dependency')
  const pins =
    selected ?? profile.packages.map((p) => ({ id: JSON.parse(p.manifest).id, digest: p.digest }))
  const names = new Map<string, () => string>()
  const dimensions = new Map<string, () => string>()
  const effects = new Map<string, () => string>()
  const hints: Record<string, () => string> = Object.create(null)
  const tabs: { label: () => string; icon: string; sprite: string; items: string[] }[] = []
  let catalogIcons: Partial<Record<'all' | 'personal' | 'search', string>> = {}
  let raw = ''
  let labels: Record<string, () => string> = {}
  const actions: PackAction[] = []
  const audio: { owner: string; raw?: string }[] = []
  let theme
  for (const { id, digest } of pins) {
    const p = profile.packages.find((p) => p.digest === digest && JSON.parse(p.manifest).id === id)
    if (!p) throw new Error('cv:dependency')
    audio.push({ owner: id, raw: p.sounds })
    const local = localizedLabels(JSON.parse(p.zh ?? '{}'), JSON.parse(p.en ?? '{}'))
    actions.push(...readActions(id, p.actions, local))
    for (const [key, text] of Object.entries(local)) {
      if (key.startsWith('dimension_')) dimensions.set(id + ':' + key.slice(10), text)
      if (key.startsWith('effect_')) effects.set(id + ':' + key.slice(7), text)
      if (key.startsWith('item_')) names.set(id + ':' + key.slice(5), text)
      if (key.startsWith('hint_')) hints[id + ':' + key] = text
    }
    if (id === profile.root) {
      raw = p.ui ?? ''
      labels = local
      if (p.creative !== undefined) {
        let config
        try {
          config = JSON.parse(p.creative)
        } catch {
          throw new Error('cv:uiInvalid')
        }
        const groups = config?.tabs
        if (!Array.isArray(groups) || !groups.length || groups.length > 10)
          throw new Error('cv:uiInvalid')
        const validId = (key: unknown) =>
          typeof key === 'string' && /^[a-z][a-z0-9_]{0,63}:[a-z][a-z0-9_]{0,63}$/.test(key)
        if (config.icons !== undefined) {
          if (
            !config.icons ||
            typeof config.icons !== 'object' ||
            Array.isArray(config.icons) ||
            Object.entries(config.icons).some(
              ([key, id]) => !['all', 'personal', 'search'].includes(key) || !validId(id),
            )
          )
            throw new Error('cv:uiInvalid')
          catalogIcons = config.icons
        }
        for (const group of groups) {
          if (
            !group ||
            typeof group.label !== 'string' ||
            !Object.hasOwn(local, group.label) ||
            !validId(group.icon) ||
            !Array.isArray(group.items) ||
            group.items.length > 1024 ||
            !group.items.every(validId)
          )
            throw new Error('cv:uiInvalid')
          tabs.push({
            label: local[group.label]!,
            icon: group.icon,
            sprite: `tab_icon_${id}-${group.label}`,
            items: Array.from(new Set<string>(group.items)),
          })
        }
      }
      if (p.theme) theme = { owner: id, raw: p.theme }
    } else if (p.ui || p.theme || p.creative !== undefined) throw new Error('cv:uiDenied')
  }
  return {
    tabs,
    catalogIcons,
    actions,
    audio,
    owner: profile.root,
    raw,
    labels,
    hints,
    theme,
    dimension: (id: string) => dimensions.get(id)?.() ?? id,
    effect: (id: string) => effects.get(id)?.() ?? id,
    name: (id: string) => names.get(id)?.() ?? t('bag.unknown', { id }),
  }
}
export function hostCatalog(host: Play) {
  const bytes = (host.constructor as typeof Play).network_catalog(
    JSON.stringify(sessions.get(host)),
  )
  if (bytes?.length !== 66) throw new Error('cv:serverPacks')
  return new Uint8Array(bytes)
}
