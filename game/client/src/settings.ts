export const defaults = {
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
export function valid(s: Settings) {
  const keys = directions.map((k) => s[k])
  return (
    typeof s.trail === 'boolean' &&
    (s.theme === 'default' || s.theme === 'pine') &&
    keys.every((k) => /^Key[A-Z]$|^Arrow(Up|Left|Down|Right)$/.test(k)) &&
    new Set(keys).size === 4 &&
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
      const migrated = { trail: false, theme: 'default', ...stored }
      if (valid(migrated)) return migrated as Settings
    }
  } catch {
    /* Storage may be disabled. */
  }
  return { ...defaults }
}
