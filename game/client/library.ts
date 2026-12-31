import { createHash } from 'node:crypto'
import { existsSync, globSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'

// Only the build operator chooses directories. Never traverse the local resource cache.
export function pack(directory: string) {
  const read = (path: string) => readFileSync(resolve(directory, path), 'utf8')
  const optional = (path: string) => (existsSync(resolve(directory, path)) ? read(path) : undefined)
  const files: Record<string, string> = {}
  for (const path of globSync(['data/blocks/*.json', 'data/workshop.json', 'data/worldgen.json'], {
    cwd: directory,
  }).sort())
    files[path] = read(path)
  if (existsSync(resolve(directory, 'world.json'))) files['data/worldgen.json'] = read('world.json')
  const bytes = {
    manifest: read('manifest.json'),
    game: optional('game.json'),
    files,
    creative: optional('ui/creative.json'),
    ui: optional('ui/panels.json') ?? optional('ui.json'),
    actions: optional('ui/actions.json'),
    sounds: optional('ui/sounds.json'),
    theme: optional('ui/theme.json'),
    zh: optional('localization/zh-CN.json'),
    en: optional('localization/en-US.json'),
  }
  return { ...bytes, digest: createHash('sha256').update(JSON.stringify(bytes)).digest('hex') }
}
export function library(root: string, path?: string) {
  const profiles: Record<
    string,
    { root: string; roots: Record<string, string>; packages: string[] }
  > = path ? JSON.parse(readFileSync(resolve(root, path), 'utf8')) : {}
  profiles.default = { root: 'craftverse', roots: { craftverse: '*' }, packages: ['game/content'] }
  // Historical worlds resolve by the exact archived bytes, never by latest version.
  for (const version of ['p08', 'p09', 'p10']) {
    profiles[version] = { ...profiles.default, packages: ['game/content/history/' + version] }
  }
  return Object.fromEntries(
    Object.entries(profiles).map(([name, p]) => [
      name,
      { ...p, packages: p.packages.map((dir) => pack(resolve(root, dir))) },
    ]),
  )
}
