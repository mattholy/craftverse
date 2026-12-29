import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createServer } from 'node:http'
import { once } from 'node:events'
import { extname, resolve } from 'node:path'
import { chromium } from '@playwright/test'
import { deploy, digest, snapshot } from './pages.mjs'

const sha =
  process.env.GITHUB_SHA ?? execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
const env = {
  CLOUDFLARE_ACCOUNT_ID: 'fixture-account',
  CLOUDFLARE_API_TOKEN: 'fixture-token',
  PAGES_PROJECT: 'fixture-site',
}
const push = { name: 'push', ref: 'refs/heads/main', sha }
const release = (tag) => ({
  name: 'release',
  action: 'published',
  tag,
  draft: false,
  prerelease: false,
  verified: true,
  sha,
})

function build(version) {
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

const servers = []
async function serve(current) {
  const server = createServer((req, res) => {
    const site = current()
    const path = req.url === '/' ? 'index.html' : req.url.slice(1)
    if (!site?.has(path) || path === '_headers') return res.writeHead(404).end()
    const rules = site.get('_headers').toString().trim().split('\n')
    const rule = rules.findIndex((line) =>
      line.endsWith('*') ? req.url.startsWith(line.slice(0, -1)) : line === req.url,
    )
    if (rule >= 0) res.setHeader('Cache-Control', rules[rule + 1].split(': ')[1])
    res.setHeader(
      'Content-Type',
      {
        '.html': 'text/html',
        '.js': 'text/javascript',
        '.css': 'text/css',
        '.svg': 'image/svg+xml',
        '.wasm': 'application/wasm',
        '.json': 'application/json',
      }[extname(path)],
    )
    res.end(site.get(path))
  })
  servers.push(server)
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return 'http://127.0.0.1:' + server.address().port
}

async function verify(browser, url, { manifest }) {
  const response = await fetch(url + '/version.json')
  assert.equal(response.headers.get('cache-control'), 'no-cache')
  assert.deepEqual(await response.json(), manifest)
  let size = 0
  for (const [path, hash] of Object.entries(manifest.files)) {
    const asset = await fetch(path === 'index.html' ? url : url + '/' + path)
    assert.equal(asset.status, 200)
    if (path === 'index.html') assert.equal(asset.headers.get('cache-control'), 'no-cache')
    if (path.startsWith('assets/'))
      assert.equal(asset.headers.get('cache-control'), 'public, max-age=31536000, immutable')
    if (path.endsWith('.wasm')) assert.equal(asset.headers.get('content-type'), 'application/wasm')
    const bytes = Buffer.from(await asset.arrayBuffer())
    assert.equal(digest(bytes), hash)
    size += bytes.length
  }
  const page = await browser.newPage()
  const ready = async () => {
    await page.locator('footer[data-state=ready]').waitFor({ timeout: 5000 })
    assert.equal(await page.getByTestId('probe').innerText(), manifest.version + ' · Worker #1')
  }
  const start = performance.now()
  await page.goto(url + '/#/diagnostics')
  await ready()
  const coldMs = Math.round(performance.now() - start)
  await page.reload()
  await ready()
  const transfers = await page.evaluate(() =>
    performance
      .getEntriesByType('resource')
      .filter((entry) => entry.name.includes('/assets/'))
      .map((entry) => entry.transferSize),
  )
  assert.ok(transfers.length > 0)
  console.log({
    url,
    version: manifest.version,
    size,
    coldMs,
    warmCached: transfers.filter((n) => n === 0).length,
    warmRequests: transfers.length,
  })
  await page.close()
}

const history = new Map()
let active
const adapter = {
  async publish({ target, key, site, account, token, project }) {
    assert.ok(
      account === env.CLOUDFLARE_ACCOUNT_ID &&
        token === env.CLOUDFLARE_API_TOKEN &&
        project === env.PAGES_PROJECT,
    )
    if (history.has(key)) return 'duplicate'
    history.set(key, site)
    if (target === 'preview') return serve(() => site)
    active = site
    return 'published'
  },
  rollback(tag) {
    assert.ok(tag.startsWith('v') && history.has(tag))
    active = history.get(tag)
  },
}

const previous = release('v2026.12.28')
const next = release('v2026.12.29')
for (const event of [
  { name: 'pull_request' },
  { ...push, ref: 'refs/heads/topic' },
  { ...next, action: 'created' },
  { ...next, draft: true },
  { ...next, prerelease: true },
  { ...next, verified: false },
  release('v2026.02.30'),
  release('v2026.12.29-dev.001'),
]) {
  assert.equal(await deploy(event), 'skipped')
}
const browser = await chromium.launch()
try {
  const production = await serve(() => active)
  const first = build(previous.tag)
  for (const key of Object.keys(env)) {
    await assert.rejects(
      deploy(previous, first, { ...env, [key]: '' }, adapter),
      new RegExp('Missing deployment setting ' + key),
    )
  }
  await assert.rejects(deploy(next, first, env, adapter), /Unexpected/)
  await assert.rejects(
    deploy(previous, first, { ...env, CLOUDFLARE_API_TOKEN: 'html' }, adapter),
    /Unsafe/,
  )
  const corrupted = new Map(first.files)
  corrupted.set('index.html', Buffer.from('broken'))
  await assert.rejects(deploy(previous, { ...first, files: corrupted }, env, adapter), /corrupt/)
  const missing = new Map(first.files)
  missing.delete([...missing.keys()].find((path) => path.endsWith('.wasm')))
  await assert.rejects(deploy(previous, { ...first, files: missing }, env, adapter), /Incomplete/)
  assert.equal(history.size, 0)
  await deploy(previous, first, env, adapter)
  await verify(browser, production, first)
  const dev = build('v2026.12.29-dev.001')
  const preview = await deploy(push, dev, env, adapter)
  assert.notEqual(preview, production)
  await verify(browser, preview, dev)
  await verify(browser, production, first)
  const second = build(next.tag)
  const publish = () => deploy(next, second, env, adapter)
  assert.deepEqual(await Promise.all([publish(), publish()]), ['published', 'duplicate'])
  await verify(browser, production, second)
  adapter.rollback(previous.tag)
  assert.equal(await publish(), 'duplicate')
  await verify(browser, production, first)
  console.log('Pages rehearsal passed')
} finally {
  for (const server of servers) server.close()
  await browser.close()
  execFileSync(process.execPath, ['scripts/wasm.mjs'], { stdio: 'inherit' })
}
