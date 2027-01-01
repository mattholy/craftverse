import validate from 'virtual:cv-theme-schema'
import pine from '../../../../mod_sdk/examples/pine/ui/theme.json?raw'
import manifest from '../../../../mod_sdk/examples/pine/manifest.json'
import type { Settings } from '../settings'

interface Layer {
  owner: string
  raw: string
}
interface Tokens {
  accent: string
  surface: string
  slot: string
  radius: number
}

// Only these four presentation values can reach the scoped stylesheet.
// Apply low priority first. An invalid layer never publishes partial tokens.
export function resolveThemes(layers: Layer[]) {
  const style: Record<string, string> = {}
  const sources: Partial<Record<keyof Tokens, string>> = {}
  const rejected: string[] = []
  for (const { owner, raw } of layers) {
    try {
      if (raw.length > 4096) throw new Error()
      const value = JSON.parse(raw)
      if (!validate(value)) throw new Error()
      const tokens: Partial<Tokens> = value.tokens
      for (const key of ['surface', 'slot', 'accent', 'radius'] as const) {
        const token = tokens[key]
        if (token === undefined) continue
        style['--cv-' + key] = typeof token === 'number' ? token + 'px' : token
        sources[key] = owner
      }
    } catch {
      rejected.push(owner)
    }
  }
  return { style, sources, rejected }
}
export function selectedTheme(name: Settings['theme'], root?: Layer, world: Layer[] = []) {
  return resolveThemes([
    ...(root ? [root] : []),
    ...(name === 'pine' ? [{ owner: manifest.id, raw: pine }] : []),
    ...world,
  ])
}
