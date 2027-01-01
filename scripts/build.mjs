import { execFileSync } from 'node:child_process'
import { identity } from './version.mjs'
const build = identity()
console.log(build)
const env = {
  ...process.env,
  CV_VERSION: build.version,
  GITHUB_SHA: build.sha,
  CV_DIRTY: String(build.dirty),
}
const run = (...args) =>
  execFileSync(process.execPath, [process.env.npm_execpath, ...args], { env, stdio: 'inherit' })
const mode = process.argv[2]
if (mode === 'smoke' || mode === 'test:browser' || mode === 'wasm') run(mode + ':inner')
else {
  if (mode === 'build') run('build:panel')
  if (mode === 'build')
    execFileSync('cargo', ['build', '--workspace', '--locked'], { env, stdio: 'inherit' })
  run('wasm:inner')
  run('--filter', '@craftverse/client', mode)
}
