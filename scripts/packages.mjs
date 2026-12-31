import './package-boundaries.mjs'
import { execFileSync } from 'node:child_process'
const env = { ...process.env, CV_GAME_CONFIG: 'tests/fixtures/games.json' }
const run = (...args) => execFileSync(process.execPath, args, { env, stdio: 'inherit' })
run(process.env.npm_execpath, 'build')
run('scripts/session.mjs', '--record')
run(
  process.env.npm_execpath,
  'exec',
  'playwright',
  'test',
  'tests/packages.spec.js',
  '--workers=1',
  '--forbid-only',
)
