import { spawnSync } from 'node:child_process'
import { serverLibrary } from './server-library.mjs'

const [profile, ...args] = process.argv.slice(2)
let selection
try {
  selection = serverLibrary(profile)
} catch {
  // Let the native host report invalid operator input in the selected locale.
}
const run = spawnSync(
  'cargo',
  ['run', '--locked', '--release', '-q', '-p', 'craftverse-server', '--', '--serve', ...args],
  {
    stdio: ['pipe', 'inherit', 'inherit'],
    input: selection ?? 'null',
  },
)
process.exitCode = run.status ?? 1
