// Distance is in 16 m chunks, mesh budget in KiB. Keep the stored IDs stable.
export const videoPresets = {
  economy: { width: 1920, height: 1080, distance: 64, budget: 16384 },
  balanced: { width: 2560, height: 1440, distance: 256, budget: 32768 },
  fine: { width: 3200, height: 1800, distance: 512, budget: 65536 },
  cine: { width: 3840, height: 2160, distance: 2048, budget: 131072 },
}
type Quality = keyof typeof videoPresets
export const distances = [0, 64, 128, 256, 512, 1024, 2048, 4096] as const
export const budgets = [64, 192, 768, 8192, 16384, 32768, 65536, 131072]

function isQuality(id: unknown): id is Quality {
  return typeof id === 'string' && Object.hasOwn(videoPresets, id)
}

export function preset(quality: Quality) {
  const { distance, budget } = videoPresets[quality]
  return { quality, distance, budget }
}

export function renderSize(quality: Quality, width: number, height: number, dpr: number) {
  const cap = videoPresets[quality]
  const ratio = Math.min(dpr, cap.width / width, cap.height / height)
  return [Math.round(width * ratio), Math.round(height * ratio)] as const
}

export const defaults = {
  language: 'auto' as 'auto' | 'zh-CN' | 'en-US',
  ...preset('balanced'),
  fps: false,
  scale: 100,
  reduce: false,
  cues: false,
  mouse: false,
  inventory: 'KeyE',
  jump: 'Space',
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
export const controls = [...directions, 'inventory', 'jump'] as const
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
  const used = new Set([...keys, ...Object.keys(shortcuts)])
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
    distances.some((d) => d === s.distance) &&
    budgets.includes(s.budget) &&
    isQuality(s.quality) &&
    typeof s.fps === 'boolean' &&
    [75, 100, 125, 150].includes(s.scale) &&
    [s.reduce, s.cues, s.mouse].every((v) => typeof v === 'boolean') &&
    keys.every((k) => !Object.hasOwn(shortcuts, k)) &&
    (s.theme === 'default' || s.theme === 'pine') &&
    controls.every(
      (key) =>
        (key === 'jump' && s[key] === 'Space') ||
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
      // Fill in missing fields from the preset while preserving manual overrides.
      const quality = stored.quality ?? defaults.quality
      if (!isQuality(quality)) return { ...defaults }
      const migrated = { ...defaults, ...preset(quality), ...stored }
      if (valid(migrated)) return migrated as Settings
    }
  } catch {
    /* Storage may be disabled. */
  }
  return { ...defaults }
}
