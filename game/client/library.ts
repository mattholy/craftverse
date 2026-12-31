import { createHash } from 'node:crypto'
import { existsSync, globSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'

// Only the build operator chooses directories. Never traverse the local resource cache.
export function pack(directory: string, archive?: string) {
  const read = (path: string) =>
    readFileSync(
      resolve(archive && existsSync(resolve(archive, path)) ? archive : directory, path),
      'utf8',
    )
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
    ui: optional('ui/panels.json') ?? optional('ui.json'),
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
  // P08 saves retain their actual bytes and lock, including the original start.
  const previous = pack(resolve(root, 'game/content'), resolve(root, 'game/content/history/p08'))
  if (previous.digest !== '593c26c860ab64c0d7eb887199799d4cd4ca15865eda281c243adc661be68252')
    throw new Error('Invalid P08 archive')
  return Object.fromEntries(
    Object.entries({ ...profiles, p08: profiles.default }).map(([name, p]) => [
      name,
      {
        ...p,
        packages: p.packages.map((dir) => (name === 'p08' ? previous : pack(resolve(root, dir)))),
      },
    ]),
  )
}
