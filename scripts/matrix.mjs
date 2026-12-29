import { execFileSync } from 'node:child_process'
const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
if (git('status', '--porcelain')) throw new Error('Use a clean checkout for matrix rehearsal')
const sha = git('rev-parse', 'HEAD')
const env = { ...process.env, GITHUB_SHA: sha, CV_VERSION: 'v2026.12.29', CV_MATRIX: '1' }
const linux = process.arch === 'arm64' ? 'aarch64-unknown-linux-musl' : 'x86_64-unknown-linux-musl'
for (const target of ['sdk', 'aarch64-apple-darwin', 'x86_64-pc-windows-gnu', linux]) {
  execFileSync('python3', ['scripts/package.py', target], { env, stdio: 'inherit' })
}
execFileSync(process.execPath, ['scripts/pages-rehearsal.mjs'], { env, stdio: 'inherit' })
