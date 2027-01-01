import { kind } from './version.mjs'
import { createHash } from 'node:crypto'
import { readdirSync, readFileSync, statSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { join, resolve, sep } from 'node:path'

export const digest = (bytes) => createHash('sha256').update(bytes).digest('hex')

// Inputs come from the trusted runner and release verifier, never from a PR artifact.
export function channel(event) {
  if (event.name === 'push' && event.ref === 'refs/heads/main') return 'preview'
  if (
    event.name !== 'release' ||
    event.action !== 'published' ||
    event.draft !== false ||
    event.prerelease !== false ||
    event.verified !== true ||
    kind(event.tag) !== 'release'
  )
    return
  return 'production'
}

export function buildSite(version, sha) {
  const options = {
    env: { ...process.env, CV_BASE: '/', CV_VERSION: version, GITHUB_SHA: sha },
    stdio: 'inherit',
  }
  execFileSync(process.execPath, ['scripts/wasm.mjs'], options)
  const directory = resolve('dist/pages', version)
  execFileSync(
    process.execPath,
    [
      process.env.npm_execpath,
      '--filter',
      '@craftverse/client',
      'build',
      '--outDir',
      directory,
      '--emptyOutDir',
    ],
    options,
  )
  return snapshot(directory, version, sha)
}

export function snapshot(directory, version, sha) {
  const files = new Map()
  for (const name of readdirSync(directory, { recursive: true }).sort()) {
    const path = join(directory, name)
    if (statSync(path).isFile()) files.set(name.split(sep).join('/'), readFileSync(path))
  }
  const manifest = {
    version,
    sha,
    base: '/',
    files: Object.fromEntries(Array.from(files, ([name, bytes]) => [name, digest(bytes)])),
  }
  return { files, manifest }
}

export async function deploy(event, artifact, env, pages) {
  const target = channel(event)
  if (!target) return 'skipped'
  const { manifest, files } = artifact
  const { sha, version } = manifest
  if (
    !/^[a-f0-9]{40}$/.test(sha) ||
    sha !== event.sha ||
    manifest.base !== '/' ||
    (target === 'production' ? version !== event.tag : kind(version) !== 'dev')
  )
    throw new Error('Unexpected Pages version, commit or base')
  for (const key of ['CLOUDFLARE_ACCOUNT_ID', 'CLOUDFLARE_API_TOKEN', 'PAGES_PROJECT']) {
    if (!env[key]?.trim()) throw new Error('Missing deployment setting ' + key)
  }
  const secrets = [env.CLOUDFLARE_ACCOUNT_ID, env.CLOUDFLARE_API_TOKEN]
  validateSite(artifact)
  const site = new Map(files)
  site.set(
    'version.json',
    Buffer.from(JSON.stringify({ version, sha, base: '/', files: manifest.files })),
  )
  site.set(
    '_headers',
    Buffer.from(
      '/\n  Cache-Control: no-cache\n/version.json\n  Cache-Control: no-cache\n/sw.js\n  Cache-Control: no-cache\n/offline.json\n  Cache-Control: no-cache\n/assets/*\n  Cache-Control: public, max-age=31536000, immutable\n',
    ),
  )
  for (const bytes of site.values()) {
    if (secrets.some((value) => bytes.includes(value))) throw new Error('Unsafe deployment content')
  }
  // Adapter must atomically claim this key in deployment history, including across retries.
  return pages.publish({
    target,
    releaseId: event.id,
    manifestHash: event.hash,
    key: target === 'production' ? version : sha,
    site,
    sha,
    project: env.PAGES_PROJECT,
    account: env.CLOUDFLARE_ACCOUNT_ID,
    token: env.CLOUDFLARE_API_TOKEN,
  })
}

export function validateSite({ files, manifest }) {
  if (
    !files.has('index.html') ||
    files.size !== Object.keys(manifest.files).length ||
    !Array.from(files.keys()).some((path) => path.endsWith('.wasm')) ||
    !Array.from(files.keys()).some((path) => /\.worker-[\w-]+\.js$/.test(path))
  )
    throw new Error('Incomplete site')
  for (const [path, bytes] of files) {
    // Only the two original title assets belong in a published client.
    const menuAsset = /^assets\/(mill|granite)-[\w-]+\.png$/.exec(path)
    if (
      (menuAsset
        ? !bytes.equals(
            readFileSync(new URL('../game/client/src/' + menuAsset[1] + '.png', import.meta.url)),
          )
        : !/^(index\.html|offline\.json|sw\.js|icon\.svg|assets\/[\w.-]+\.(js|css|wasm))$/.test(
            path,
          )) ||
      digest(bytes) !== manifest.files[path]
    )
      throw new Error('Unsafe or corrupt site')
  }
}
