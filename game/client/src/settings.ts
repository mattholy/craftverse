// Distance is in 16 m chunks, mesh budget in KiB. Keep the stored IDs stable.
export const qualities = ['economy', 'balanced', 'fine', 'cine', 'custom'] as const
export type Quality = (typeof qualities)[number]
export type Video = { height: number; distance: number; budget: number }
export const resolutions = [720, 1080, 1440, 1800, 2160]
export const distances = [0, 64, 128, 256, 512, 1024, 2048, 4096]
export const budgets = [64, 192, 768, 8192, 16384, 32768, 65536, 131072]
const videoPresets: Record<Exclude<Quality, 'custom'>, Video> = {
  economy: { height: 1080, distance: 64, budget: 16384 },
  balanced: { height: 1440, distance: 256, budget: 32768 },
  fine: { height: 1800, distance: 512, budget: 65536 },
  cine: { height: 2160, distance: 2048, budget: 131072 },
}

export function activeVideo(settings: Settings): Video {
  return settings.quality === 'custom' ? settings.customVideo! : videoPresets[settings.quality]
}

function validVideo(video: Video) {
  return (
    resolutions.includes(video.height) &&
    distances.includes(video.distance) &&
    budgets.includes(video.budget)
  )
}

export function renderSize(limit: number, width: number, height: number, dpr: number) {
  const ratio = Math.min(dpr, (limit * 16) / (9 * width), limit / height)
  return [Math.round(width * ratio), Math.round(height * ratio)] as const
}

// Gameplay uses physical positions. Menu confirmation and back are UI-only.
export const padDefaults = {
  jump: 0,
  crouch: 1,
  sprint: 10,
  crawl: 11,
  craft: 2,
  inventory: 3,
  dig: 7,
  place: 6,
  previous: 4,
  next: 5,
  perspective: 12,
  drop: 13,
  emote: 14,
  chat: 15,
}
export type PadAction = keyof typeof padDefaults
export const padActions = Object.keys(padDefaults) as PadAction[]
export const optionalPad = new Set<PadAction>(['crawl', 'perspective', 'drop', 'emote', 'chat'])
export const padChoices = [0, 1, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15]
export const padFamilies = ['xbox', 'playstation', 'switch'] as const
export type PadFamily = (typeof padFamilies)[number]
export function physicalButton(settings: Settings, code: number) {
  if (settings.swap && (code === 6 || code === 7)) return 13 - code
  return code
}
export const defaults = {
  padBindings: { ...padDefaults },
  padStyle: 'auto' as 'auto' | PadFamily,
  language: 'auto' as 'auto' | 'zh-CN' | 'en-US',
  quality: 'balanced' as Quality,
  customVideo: null as Video | null,
  fps: false,
  scale: 100,
  reduce: false,
  cues: false,
  guide: true,
  mouse: false,
  inventory: 'KeyE',
  jump: 'Space',
  sprint: 'Shift',
  crouch: 'Control',
  crawl: 'KeyZ',
  bindings: {} as Record<string, { key: string; pad: string }>,
  theme: 'default' as 'default' | 'pine',
  forward: 'KeyW',
  left: 'KeyA',
  back: 'KeyS',
  right: 'KeyD',
  sensitivity: 100,
  volume: 80,
  deadzone: 15,
  curve: 1,
  invert: false,
  swap: false,
  confirm: 0,
}
export type Settings = typeof defaults
export const directions = ['forward', 'left', 'back', 'right'] as const
export const settingsKey = 'craftverse.settings.1'
export const controls = [...directions, 'inventory', 'jump', 'sprint', 'crouch', 'crawl'] as const
export const modifiers = ['Shift', 'Control']
export function binding(code: string) {
  return code.replace(/^(Shift|Control)(Left|Right)$/, '$1')
}
export function held(keys: Set<string>, key: string) {
  return (
    keys.has(key) ||
    (modifiers.includes(key) && (keys.has(key + 'Left') || keys.has(key + 'Right')))
  )
}
export const shortcuts: Record<string, string> = {
  KeyJ: 'trial',
  KeyU: 'insert',
  KeyO: 'extract',
  KeyR: 'use',
  KeyV: 'strike',
  KeyB: 'shoot',
  KeyH: 'tame',
  KeyG: 'breed',
  KeyT: 'trade',
}
export const padCodes = ['8', '11', '12', '13', '14', '15']
export function valid(s: Settings, active: string[] = []) {
  const keys = controls.map((k) => s[k])
  if (!s.bindings || typeof s.bindings !== 'object' || Array.isArray(s.bindings)) return false
  if (!s.padBindings || typeof s.padBindings !== 'object') return false
  const buttons = padActions.flatMap((action) => {
    const code = s.padBindings[action]
    return code === -1 && optionalPad.has(action) ? [] : [code]
  })
  if (
    !buttons.every((code) => padChoices.includes(code)) ||
    new Set(buttons).size !== buttons.length
  )
    return false
  const used = new Set([...keys, ...Object.keys(shortcuts), ...buttons.map(String)])
  for (const id of active) {
    const binding = s.bindings[id]
    if (!binding) continue
    if (
      typeof binding.key !== 'string' ||
      typeof binding.pad !== 'string' ||
      (binding.key && !/^(Key[A-Z]|Mouse1)$/.test(binding.key)) ||
      (binding.pad && !padCodes.includes(binding.pad))
    )
      return false
    for (const code of [binding.key, binding.pad]) {
      if (!code) continue
      if (used.has(code)) return false
      used.add(code)
    }
  }

  return (
    ['auto', 'zh-CN', 'en-US'].includes(s.language) &&
    qualities.includes(s.quality) &&
    (s.customVideo === null ? s.quality !== 'custom' : validVideo(s.customVideo)) &&
    typeof s.fps === 'boolean' &&
    [75, 100, 125, 150].includes(s.scale) &&
    [s.reduce, s.cues, s.mouse, s.guide].every((v) => typeof v === 'boolean') &&
    keys.every((k) => !Object.hasOwn(shortcuts, k)) &&
    (s.theme === 'default' || s.theme === 'pine') &&
    controls.every(
      (key) =>
        (key === 'jump' && s[key] === 'Space') ||
        ((key === 'sprint' || key === 'crouch') && modifiers.includes(s[key])) ||
        /^Key[A-Z]$|^Arrow(Up|Left|Down|Right)$/.test(s[key]),
    ) &&
    new Set(keys).size === keys.length &&
    [s.sensitivity, s.volume, s.deadzone].every(Number.isInteger) &&
    s.sensitivity >= 25 &&
    s.sensitivity <= 250 &&
    s.volume >= 0 &&
    s.volume <= 100 &&
    s.deadzone >= 0 &&
    s.deadzone <= 80 &&
    [1, 2].includes(s.curve) &&
    (s.padStyle === 'auto' || padFamilies.includes(s.padStyle)) &&
    [0, 1].includes(s.confirm) &&
    typeof s.swap === 'boolean' &&
    typeof s.invert === 'boolean'
  )
}
// Upgrade the original nine-button layout once. Custom assignments take
// precedence over new defaults, including existing extension shortcuts.
function upgradeBindings(s: Settings, old: Partial<Settings['padBindings']>) {
  const legacy = { ...padDefaults, inventory: 2, crouch: 10, sprint: 11 }
  const occupied = new Set(
    Object.values(s.bindings)
      .filter((b) => padCodes.includes(b?.pad))
      .map((b) => Number(b.pad)),
  )
  const result = { ...padDefaults }
  const pending: PadAction[] = []
  for (const action of padActions) {
    const code = old[action]
    if (
      code !== undefined &&
      code !== legacy[action] &&
      padChoices.includes(code) &&
      !occupied.has(code)
    ) {
      result[action] = code
      occupied.add(code)
    } else pending.push(action)
  }
  // Migrate required actions before optional shortcuts when mods use the D-pad.
  for (const optional of [false, true]) {
    const missing: PadAction[] = []
    for (const action of pending) {
      if (optionalPad.has(action) !== optional) continue
      if (occupied.has(result[action])) missing.push(action)
      else occupied.add(result[action])
    }
    for (const action of missing) {
      result[action] = padChoices.find((n) => !occupied.has(n)) ?? -1
      occupied.add(result[action])
    }
  }
  return result
}
export function preferences() {
  try {
    const stored = JSON.parse(localStorage.getItem(settingsKey) ?? 'null')
    if (stored) {
      // Earlier versions stored manual overrides alongside the active preset.
      const { distance, budget, ...rest } = stored
      const migrated: Settings = { ...defaults, ...rest }
      if (!rest.padBindings || 'flight' in rest.padBindings)
        migrated.padBindings = upgradeBindings(migrated, rest.padBindings ?? {})
      if (!rest.crawl) {
        const taken = new Set([
          ...controls.filter((k) => k !== 'crawl').map((k) => migrated[k]),
          ...Object.values(migrated.bindings).map((b) => b?.key),
        ])
        migrated.crawl =
          [
            defaults.crawl,
            'KeyC',
            ...Array.from('ABCDEFGHIJKLMNOPQRSTUVWXYZ', (k) => 'Key' + k),
          ].find((k) => !taken.has(k) && !Object.hasOwn(shortcuts, k)) ?? defaults.crawl
      }
      if (!valid(migrated)) return { ...defaults }
      if (distance !== undefined || budget !== undefined) {
        const base = activeVideo(migrated)
        const video = {
          height: base.height,
          distance: distance ?? base.distance,
          budget: budget ?? base.budget,
        }
        if (!validVideo(video)) return { ...defaults }
        if (video.distance !== base.distance || video.budget !== base.budget) {
          migrated.quality = 'custom'
          migrated.customVideo = video
        }
      }
      return migrated
    }
  } catch {
    /* Storage may be disabled. */
  }
  return { ...defaults }
}
