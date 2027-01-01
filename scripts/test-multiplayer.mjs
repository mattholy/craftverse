import { execFileSync } from 'node:child_process'

const env = { ...process.env, CV_GAME_CONFIG: 'tests/fixtures/games.json' }
execFileSync(process.execPath, [process.env.npm_execpath, 'build'], { env, stdio: 'inherit' })
await import('./multiplayer.mjs')
