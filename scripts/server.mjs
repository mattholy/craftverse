import { spawnSync } from 'node:child_process'
import { library } from '../game/client/library.ts'

const [profile = 'default', ...args] = process.argv.slice(2)
let selection
try {
  const games = library(process.cwd(), process.env.CV_GAME_CONFIG)
  if (Object.hasOwn(games, profile)) selection = games[profile]
} catch {
  // Let the native host report invalid operator input in the selected locale.
}
const run = spawnSync(
  'cargo',
  ['run', '--locked', '--release', '-q', '-p', 'craftverse-server', '--', '--serve', ...args],
  {
    stdio: ['pipe', 'inherit', 'inherit'],
    input: JSON.stringify(selection ?? null),
  },
)
process.exitCode = run.status ?? 1
