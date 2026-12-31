// Only the bundled UI example has a preference. Package installation is not exposed.
const key = (id: string) => 'craftverse.world.' + id + '.trail'

export function trailEnabled(id: string) {
  try {
    return localStorage.getItem(key(id)) === '1'
  } catch {
    return false
  }
}

export function setTrail(id: string, enabled: boolean) {
  if (enabled) localStorage.setItem(key(id), '1')
  else localStorage.removeItem(key(id))
}
