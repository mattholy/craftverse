import type { Identity } from './vault'

export type Character = { publicKey: string; name: string; fingerprint: string }
export function describe({ publicKey, profile, fingerprint }: Identity): Character {
  return { publicKey, name: profile.name, fingerprint }
}

// Keep the hint on this device, outside the world archive. Only an actual
// session start should update it, never opening a menu or selecting a row.
type Destination = { world: string; server?: string }
function key({ world, server }: Destination) {
  return 'craftverse.visit.' + JSON.stringify([server ?? null, world])
}
const multiplayer = 'craftverse.visit.multiplayer'

export function rememberVisit(destination: Destination, character: Character) {
  try {
    const value = JSON.stringify([character.publicKey, character.fingerprint])
    localStorage.setItem(key(destination), value)
    if (destination.server !== undefined) localStorage.setItem(multiplayer, value)
  } catch {
    // Unavailable browser preferences must not interrupt the game.
  }
}
export function lastVisit(destination: Destination | 'multiplayer', characters: Character[]) {
  try {
    const raw = localStorage.getItem(destination === 'multiplayer' ? multiplayer : key(destination))
    if (!raw) return
    const [publicKey, fingerprint] = JSON.parse(raw)
    if (typeof fingerprint !== 'string' || !/^[a-f0-9]{16}$/.test(fingerprint)) return
    const character = characters.find((c) => c.publicKey === publicKey)
    return { character, fingerprint }
  } catch {
    return
  }
}
export function forgetVisit(destination: Destination) {
  localStorage.removeItem(key(destination))
}
