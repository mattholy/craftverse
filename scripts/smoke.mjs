import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { cpSync, statSync, globSync, mkdirSync, readFileSync, writeFileSync } from 'node:fs'

const archive = process.env.CV_ARCHIVE === '1'
const version = process.env.CV_VERSION ?? 'local-dev'
const sha = process.env.GITHUB_SHA
if (
  archive &&
  (!/^v\d{4}\.\d{2}\.\d{2}-dev\.\d{3}$/.test(version) || !/^[a-f0-9]{40}$/.test(sha ?? ''))
) {
  throw new Error('Development archives require a dev version and commit SHA')
}

function snapshot(base) {
  const dir = 'dist/dev/' + (base === '/' ? 'root' : 'craftverse')
  mkdirSync(dir, { recursive: true })
  // Never mix old hashed assets with the build that just passed.
  const site = dir + '/site'
  cpSync('game/client/dist', site, { recursive: true, force: false, errorOnExist: true })
  const files = {}
  for (const name of globSync('**/*', { cwd: site }).sort()) {
    const path = site + '/' + name
    if (!statSync(path).isFile()) continue
    files[name] = createHash('sha256').update(readFileSync(path)).digest('hex')
  }
  writeFileSync(
    dir + '/manifest.json',
    JSON.stringify({ version, sha, base, run: process.env.GITHUB_RUN_ID, files }, null, 2) + '\n',
  )
}

for (const base of ['/', '/craftverse/']) {
  console.log('Testing ' + base)
  execFileSync(process.execPath, [process.env.npm_execpath, 'test:browser'], {
    env: { ...process.env, CV_BASE: base },
    stdio: 'inherit',
  })
  if (archive) snapshot(base)
}
