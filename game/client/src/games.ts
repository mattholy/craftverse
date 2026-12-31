import type { Play } from './generated/gpu.js'
import { localizedLabels } from './ui/labels'
import { t } from './i18n'

export interface Profile {
  root: string
  roots: Record<string, string>
  packages: {
    manifest: string
    digest: string
    ui?: string
    zh?: string
    en?: string
    theme?: string
  }[]
}
const sessions = new WeakMap<Play, Profile>()
export function openPlay(
  gpu: { Play: typeof Play },
  world: { seed: string | number; mode: string; peak?: boolean },
) {
  const name = new URLSearchParams(location.search).get('profile') ?? 'default'
  const game = Object.hasOwn(__GAMES__, name) && __GAMES__[name]
  if (!game) throw new Error('cv:dependency')
  const host = gpu.Play.open(
    BigInt(world.seed),
    world.mode === 'creative',
    !!world.peak,
    JSON.stringify(game),
  )
  if (!host) throw new Error('cv:dependency')
  sessions.set(host, game)
  return host
}
export function presentation(host?: Play) {
  const profile = host ? sessions.get(host) : __GAMES__.default
  if (!profile) throw new Error('cv:dependency')
  const pins: { id: string; digest: string }[] = host
    ? JSON.parse(host.package_lock()).packages
    : profile.packages.map((p) => ({ id: JSON.parse(p.manifest).id, digest: p.digest }))
  const names = new Map<string, () => string>()
  const hints: Record<string, () => string> = Object.create(null)
  let raw = ''
  let labels: Record<string, () => string> = {}
  let theme
  for (const { id, digest } of pins) {
    const p = profile.packages.find((p) => p.digest === digest && JSON.parse(p.manifest).id === id)
    if (!p) throw new Error('cv:dependency')
    const local = localizedLabels(JSON.parse(p.zh ?? '{}'), JSON.parse(p.en ?? '{}'))
    for (const [key, text] of Object.entries(local)) {
      if (key.startsWith('item_')) names.set(id + ':' + key.slice(5), text)
      if (key.startsWith('hint_')) hints[id + ':' + key] = text
    }
    if (id === profile.root) {
      raw = p.ui ?? ''
      labels = local
      if (p.theme) theme = { owner: id, raw: p.theme }
    } else if (p.ui || p.theme) throw new Error('cv:uiDenied')
  }
  return {
    owner: profile.root,
    raw,
    labels,
    hints,
    theme,
    name: (id: string) => names.get(id)?.() ?? t('bag.unknown', { id }),
  }
}
