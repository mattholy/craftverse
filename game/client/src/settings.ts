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

// Logical button 0 follows menu confirmation. Back and Menu stay reserved.
export const padDefaults = {
  jump: 0,
  crouch: 10,
  sprint: 11,
  flight: 3,
  dig: 7,
  place: 6,
  previous: 4,
  next: 5,
  inventory: 2,
}
export type PadAction = keyof typeof padDefaults
export const padActions = Object.keys(padDefaults) as PadAction[]
export const padChoices = [0, 2, 3, 4, 5, 6, 7, 8, 10, 11, 12, 13, 14, 15]
export const padNames = [
  'A / ×',
  'B / ○',
  'X / □',
  'Y / △',
  'LB',
  'RB',
  'LT',
  'RT',
  'View',
  '☰',
  'L3',
  'R3',
  '↑',
  '↓',
  '←',
  '→',
]
export function physicalButton(settings: Settings, code: number) {
  if (code === 0) return settings.confirm
  if (settings.swap && (code === 6 || code === 7)) return 13 - code
  return code
}
export function padName(settings: Settings, action: PadAction) {
  return padNames[physicalButton(settings, settings.padBindings[action])]!
}
export const defaults = {
  padBindings: { ...padDefaults },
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
export const controls = [...directions, 'inventory', 'jump', 'sprint', 'crouch'] as const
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
  const buttons = padActions.map((action) => s.padBindings[action])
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
    [0, 1].includes(s.confirm) &&
    typeof s.swap === 'boolean' &&
    typeof s.invert === 'boolean'
  )
}
export function preferences() {
  try {
    const stored = JSON.parse(localStorage.getItem(settingsKey) ?? 'null')
    if (stored) {
      // Earlier versions stored manual overrides alongside the active preset.
      const { distance, budget, ...rest } = stored
      const migrated: Settings = { ...defaults, ...rest }
      if (!valid(migrated)) return { ...defaults }
      // R3 used to be available for extension actions. Preserve existing assignments.
      if (!rest.padBindings) {
        const bound = new Set(Object.values(migrated.bindings).map((b) => b?.pad))
        if (bound.has('11')) {
          const spare = padCodes.find((code) => !bound.has(code))
          if (spare) migrated.padBindings = { ...padDefaults, sprint: Number(spare) }
        }
      }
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
