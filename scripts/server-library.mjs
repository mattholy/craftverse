import { readFileSync } from 'node:fs'
import { library } from '../game/client/library.ts'

// Only the local operator can provide files. The web panel selects from this snapshot.
export function serverLibrary(active, config = process.env.CV_GAME_CONFIG) {
  const games = library(process.cwd(), config)
  const profiles = Object.fromEntries(
    Object.entries(games)
      .filter(([name]) => !['p08', 'p09', 'p10'].includes(name))
      .map(([name, game]) => [name, JSON.stringify(game)]),
  )
  const file = process.env.CV_RESOURCE_CONFIG || 'server/resources.json'
  const resources = JSON.parse(readFileSync(file, 'utf8'))
  return JSON.stringify({ active, profiles, resources })
}
