import { shallowRef } from 'vue'
import type { Replica } from './replica'

// Only recognized effects can be activated. Local controls are scoped to the
// shader, independent of the package revision, identity and server connection.
const effects = new WeakMap<Replica, number>()

export function bloomSettings(id: string) {
  const key = 'craftverse.bloom.' + id
  const strength = shallowRef(50)
  try {
    const raw = localStorage.getItem(key)
    if (raw && /^(?:100|[1-9]?[0-9])$/.test(raw)) strength.value = Number(raw)
  } catch {
    // Storage may be disabled. Keep the control usable for this session.
  }
  return {
    id,
    strength,
    set(value: number) {
      if (!Number.isInteger(value) || value < 0 || value > 100) return
      strength.value = value
      try {
        localStorage.setItem(key, String(value))
      } catch {
        // Keep the current setting in memory.
      }
    },
  }
}

// Snapshot the local preference on admission. A live replica only reads it.
export function activateBloom(game: Replica, settings: ReturnType<typeof bloomSettings>) {
  const strength = settings.strength.value
  effects.set(game, strength / 100)
  return strength
}

export function bloomStrength(game: Replica) {
  return effects.get(game) ?? 0
}
