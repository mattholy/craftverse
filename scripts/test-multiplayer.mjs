import { execFileSync } from 'node:child_process'
import { identity } from './version.mjs'

const { sha, version, dirty } = identity()
Object.assign(process.env, {
  CV_GAME_CONFIG: 'tests/fixtures/games.json',
  CV_BASE: '/',
  GITHUB_SHA: sha,
  CV_VERSION: version,
  CV_DIRTY: String(dirty),
})
execFileSync('cargo', ['build', '--locked', '--release', '-p', 'craftverse-server'], {
  stdio: 'inherit',
})
execFileSync(process.execPath, [process.env.npm_execpath, 'wasm'], { stdio: 'inherit' })
await import('./multiplayer.mjs')
const { verifyIdentity } = await import('./multiplayer-identity.mjs')
await verifyIdentity()
