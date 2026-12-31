export const scales = { economy: 0.75, balanced: 1, fine: 1.25 }
export const distances = [0, 128, 256, 512, 1024, 2048, 4096] as const
export const budgets = [64, 192, 768, 8192]
export const defaults = {
  language: 'auto' as 'auto' | 'zh-CN' | 'en-US',
  distance: 512,
  budget: 8192,
  quality: 'balanced' as keyof typeof scales,
  fps: false,
  scale: 100,
  reduce: false,
  cues: false,
  mouse: false,
  inventory: 'KeyE',
  jump: 'Space',
  bindings: {} as Record<string, { key: string; pad: string }>,
  trail: false,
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
    Object.hasOwn(scales, s.quality) &&
    typeof s.fps === 'boolean' &&
    [75, 100, 125, 150].includes(s.scale) &&
    [s.reduce, s.cues, s.mouse].every((v) => typeof v === 'boolean') &&
    keys.every((k) => !Object.hasOwn(shortcuts, k)) &&
    typeof s.trail === 'boolean' &&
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
      const migrated = { ...defaults, ...stored }
      if (valid(migrated)) return migrated as Settings
    }
  } catch {
    /* Storage may be disabled. */
  }
  return { ...defaults }
}
