// Exercise the browser package loader against deterministic GitHub responses.
// The real installation and engine validation run in test-panel and panel::packs.
import assert from 'node:assert/strict'
import { globSync, readFileSync } from 'node:fs'
import { github, local } from '../server/panel/src/packages.ts'
import {
  importedMods,
  modOptions,
  resolveMods,
  selectedMods,
} from '../server/panel/src/worldPacks.ts'

// Hidden launcher profiles can overlap. Editing only a name must not change
// the exact selection or reorder the original package list.
const pin = (id) => ({ id, version: '1', digest: id + '-digest' })
const status = {
  defaultProfile: 'default',
  profiles: [
    { id: 'bay', packages: [pin('base'), pin('bay')] },
    { id: 'reverse', packages: [pin('bay'), pin('base')] },
    { id: 'default', packages: [pin('base')] },
    { id: 'mod-coast', packages: [pin('coast')] },
  ],
  mods: [pin('bay')],
}
assert.deepEqual(
  modOptions(status).map((m) => m.value),
  ['bay', 'coast'],
)
assert.deepEqual(resolveMods(status, []), { profile: 'default', mods: [] })
assert.deepEqual(resolveMods(status, ['bay']), { profile: 'default', mods: ['bay'] })
const original = { profile: 'reverse', mods: [] }
assert.deepEqual(resolveMods(status, selectedMods(status, original), original), original)
const pins = [{ namespace: 'coast', digest: 'coast-digest' }]
assert.deepEqual(resolveMods(status, importedMods(status, pins)), {
  profile: 'mod-coast',
  mods: [],
})
assert.equal(resolveMods(status, ['missing']), undefined)
assert.equal(resolveMods(status, ['bay', 'bay']), undefined)
assert.deepEqual(importedMods(status, [{ namespace: 'bay', digest: 'wrong' }]), [])

const cwd = 'mod_sdk/examples/bay'
const files = Object.fromEntries(
  globSync('**/*.json', { cwd }).map((path) => [path, readFileSync(cwd + '/' + path, 'utf8')]),
)
const portable = JSON.stringify(files)
const folder = Object.entries(files).map(([path, text]) =>
  Object.assign(new File([text], path), { webkitRelativePath: 'bay/' + path }),
)
assert.deepEqual(await local([new File([portable], 'bay.json')]), files)
assert.deepEqual(await local(folder), files)
const prefix = 'https://github.com/team/repo'
const api = 'https://api.github.com/repos/team/repo/'
const raw = 'https://raw.githubusercontent.com/team/repo/main/'
const signal = new AbortController().signal
let calls = 0
const download = async (url, opts) => {
  assert.equal(opts.credentials, 'omit')
  assert.equal(opts.referrerPolicy, 'no-referrer')
  calls++
  if (url === api + 'git/trees/main?recursive=1')
    return Response.json({
      tree: Object.keys(files).map((path) => ({ type: 'blob', path: 'bay/' + path })),
    })
  if (url.startsWith(raw + 'bay/')) return new Response(files[url.slice((raw + 'bay/').length)])
  if (url === raw + 'bay.json') return new Response(portable)
  if (url === api + 'releases/latest' || url === api + 'releases/tags/v1.2.3')
    return Response.json({ assets: [{ id: 23, name: 'bay.json', size: portable.length }] })
  if (url === api + 'releases/assets/23') {
    assert.equal(opts.headers.Accept, 'application/octet-stream')
    return new Response(portable)
  }
  if (url === api + 'git/trees/HEAD?recursive=1') return Response.json({ tree: [] })
  throw new Error('Unexpected URL ' + url)
}
for (const url of [
  raw + 'bay.json',
  prefix + '/blob/main/bay.json',
  prefix + '/tree/main/bay',
  raw + 'bay/manifest.json',
  prefix,
  prefix + '/releases',
  prefix + '/releases/latest',
  prefix + '/releases/tag/v1.2.3',
  prefix + '/releases/download/v1.2.3/bay.json',
  prefix + '/releases/latest/download/bay.json',
])
  assert.deepEqual(await github(url, signal, download), files)
const count = calls
for (const url of [
  'http://github.com/team/repo',
  'https://github.com.invalid/team/repo',
  prefix + '/releases/download/v1.2.3/bay.wasm',
  'https://user:pass@github.com/team/repo',
])
  await assert.rejects(github(url, signal, download))
assert.equal(count, calls)
await assert.rejects(github(prefix + '/releases/download/v1.2.3/other.json', signal, download))
await assert.rejects(
  github(raw + 'bay.json', signal, async () => new Response('x'.repeat(8 * 1024 * 1024 + 1))),
  /packageSize/,
)
console.log(
  'Panel package loader preserved local SDK files and mocked GitHub repository, tag and release bytes',
)
