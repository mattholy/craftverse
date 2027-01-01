import { execFileSync } from 'node:child_process'
import { kind } from './version.mjs'
import { buildSite } from './pages.mjs'

const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
if (git('status', '--porcelain')) throw new Error('Use a clean checkout for packaging')
const sha = git('rev-parse', 'HEAD')
const release = process.argv[2] === '--release'
const version = release ? process.env.CV_VERSION : 'v2026.12.29'
if (kind(version) !== 'release' || (release && sha !== process.env.GITHUB_SHA))
  throw new Error('Invalid release identity')
if (process.env.CV_GAME_CONFIG || process.env.CV_RESOURCE_CONFIG)
  throw new Error('Use the default game and resource configuration')
const env = { ...process.env, GITHUB_SHA: sha, CV_VERSION: version, CV_MATRIX: '1' }
const options = { env, stdio: 'inherit' }
execFileSync('python3', ['scripts/package.py', 'sdk', ...(release ? ['--release'] : [])], options)
if (release) {
  buildSite(version, sha)
  execFileSync(process.execPath, ['scripts/images.mjs', '--release'], options)
} else {
  execFileSync(process.execPath, ['scripts/pages-rehearsal.mjs'], options)
}
