// Exercise the browser package loader against deterministic GitHub responses.
// The real installation and engine validation run in test-panel and panel::packs.
import assert from 'node:assert/strict'
import { globSync, readFileSync } from 'node:fs'
import { filesFor, packBytes } from './panel-fixtures.mjs'
import { catalog, stable } from './github-fixture.mjs'
import { github, githubVersions, local, validSource } from '../shared/cvpack/source.ts'
import {
  activate,
  importedMods,
  modOptions,
  resolveMods,
  selectedMods,
} from '../server/panel/src/worldPacks.ts'

// Hidden launcher profiles can overlap. Editing only a name must not change
// the exact selection or reorder the original package list.
const pin = (id) => ({ id, version: '1', digest: id + '-digest' })
const status = {
  externalKeys: [],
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

const versions = ['1.0.0', '2.0.0']
const release = (id, version) => ({ id, version, digest: id + '-' + version })
const installed = {
  ...status,
  externalKeys: versions.flatMap((v) => ['tides@' + v, 'shore@' + v]),
  mods: [...status.mods, ...versions.map((v) => release('tides', v))],
  profiles: [
    ...status.profiles,
    ...versions.map((v) => ({ id: 'mod-shore@' + v, packages: [release('shore', v)] })),
  ],
}
for (const v of versions) {
  const addon = 'tides@' + v
  const selection = { profile: 'mod-shore@' + v, mods: [addon] }
  const keys = ['shore@' + v, addon]
  assert.deepEqual(selectedMods(installed, selection), keys)
  assert.deepEqual(resolveMods(installed, keys), selection)
  assert.deepEqual(importedMods(installed, [{ namespace: 'tides', digest: 'tides-' + v }]), [addon])
}
assert.equal(resolveMods(installed, ['tides@1.0.0', 'tides@2.0.0']), undefined)
assert.equal(resolveMods(installed, ['tides']), undefined)
assert.deepEqual(activate('mods', ['tides@1.0.0', 'bay'], 'tides@2.0.0'), ['tides@2.0.0', 'bay'])
assert.deepEqual(
  activate('resources', ['base:resource:a', 'sky:resource:sun@1.0.0'], 'sky:resource:stars@2.0.0'),
  ['base:resource:a', 'sky:resource:stars@2.0.0'],
)
assert.deepEqual(activate('shaders', ['glow@1.0.0'], 'mist@2.0.0'), ['mist@2.0.0'])

const cwd = 'tests/fixtures/packs/bay'
const inputFiles = Object.fromEntries(
  globSync('**/*.json', { cwd }).map((path) => [path, readFileSync(cwd + '/' + path, 'utf8')]),
)
delete inputFiles['manifest.json']
const files = filesFor('bay', { type: ['mod'], dependencies: { craftverse: '*' } }, inputFiles)
const portable = packBytes(files)
const input = (bytes, name = 'bay.cvpack') => new File([bytes], name)
for (const stored of [true, false])
  assert.deepEqual(await local([input(packBytes(files, stored))]), files)
const corrupt = Buffer.from(portable)
corrupt[14] ^= 1
for (const invalid of [
  [input(portable, 'bay.zip')],
  [input(portable), input(portable)],
  [input(JSON.stringify(files), 'bay.json')],
  [input(JSON.stringify(files))],
  [input(packBytes({ 'resource.json': '{}' }))],
  [input(packBytes({ ...files, 'secret.json': '{}' }))],
  [input(packBytes({ ...files, '../outside.json': '{}' }))],
  [input(packBytes({ ...files, 'scripts/main.wasm': 'binary' }))],
  [input(packBytes({ ...files, 'game.json': ' '.repeat(8 * 1024 * 1024) }))],
  [input(corrupt)],
  [input(portable.subarray(0, -1))],
])
  await assert.rejects(local(invalid))
const prefix = 'https://github.com/team/repo'
const api = 'https://api.github.com/repos/team/repo/'
const signal = new AbortController().signal
const requests = []
function fixture(
  index = catalog('bay', '1.0.0', portable),
  info = stable('1.0.0'),
  body = portable,
) {
  return async (url, opts) => {
    assert.equal(opts.credentials, 'omit')
    assert.equal(opts.referrerPolicy, 'no-referrer')
    assert.equal(opts.redirect, 'error')
    requests.push(url)
    if (url === api + 'releases/latest' || url === api + 'releases/tags/v1.0.0')
      return Response.json(info)
    if (url === api + 'releases?per_page=100&page=1')
      return Response.json([
        { ...stable('9.0.0'), draft: true },
        { ...stable('8.0.0'), prerelease: true },
        stable('invalid'),
        stable('0.9.0'),
        info,
      ])
    assert.equal(opts.headers.Accept, 'application/vnd.github.raw+json')
    if (url === api + 'contents/index.json?ref=dist') return Response.json(index)
    if (url === api + 'contents/bay-1.0.0.cvpack?ref=dist') return new Response(body)
    throw new Error('Unexpected URL ' + url)
  }
}
assert.deepEqual(await githubVersions(prefix, signal, fixture()), ['1.0.0', '0.9.0'])
for (const path of [
  '',
  '.git',
  '/tree/dist',
  '/releases',
  '/releases/latest',
  '/releases/tag/v1.0.0',
  '/releases/download/v1.0.0/bay-1.0.0.cvpack',
  '/blob/dist/bay-1.0.0.cvpack',
]) {
  const url = prefix + path
  assert.ok(validSource(url))
  assert.deepEqual(await github(url, signal, fixture()), files)
}
await assert.rejects(
  githubVersions(
    prefix,
    signal,
    async () => new Response(null, { status: 403, headers: { 'x-ratelimit-remaining': '0' } }),
  ),
  /githubLimited/,
)
requests.length = 0
for (const url of [
  'http://github.com/team/repo',
  'https://github.com.invalid/team/repo',
  'https://user:pass@github.com/team/repo',
  'https://@github.com/team/repo',
  'https://github.com:443/team/repo',
  'https://raw.githubusercontent.com/team/repo/main/bay-1.0.0.cvpack',
  ...[
    '/tree/main',
    '/blob/main/bay-1.0.0.cvpack',
    '/blob/dist/bay-1.0.0.zip',
    '/releases/download/v1.0.0/bay.zip',
    '/releases/latest/download/bay.zip',
    '/releases/tag/v01.0.0',
    '/releases/tag/v1.0.0-beta',
    '/tree/../releases',
    '/tree/main/%2e%2e',
    '?token=secret',
    '#readme',
  ].map((p) => prefix + p),
]) {
  assert.equal(validSource(url), false, url)
  await assert.rejects(github(url, signal, fixture()))
}
assert.deepEqual(requests, [])
await assert.rejects(github(prefix, signal, fixture(), '1.0.0'), /githubCurrent/)
assert.deepEqual(requests, [api + 'releases/latest'])
for (const info of [
  { ...stable('1.0.0'), draft: true },
  { ...stable('1.0.0'), prerelease: true },
  stable('2.0.0'),
])
  await assert.rejects(
    github(prefix + '/releases/tag/v1.0.0', signal, fixture(undefined, info)),
    /github/,
  )
for (const change of [
  { file: '../bay-1.0.0.cvpack' },
  { file: 'bay-1.0.0.zip' },
  { size: 0 },
  { sha256: 'bad' },
  { size: 8388609 },
  { size: 1 },
  { sha256: '0'.repeat(64) },
]) {
  const index = catalog('bay', '1.0.0', portable)
  Object.assign(index.versions['1.0.0'], change)
  await assert.rejects(
    github(prefix, signal, fixture(index)),
    /githubDist|githubIntegrity|packageSize/,
  )
}
await assert.rejects(
  github(prefix, signal, fixture(catalog('bay', '2.0.0', portable))),
  /githubDist/,
)
const shader = filesFor(
  'mist',
  { type: ['resource'], resources: ['shader'], name: 'Mist' },
  {
    'resources/effects.json':
      JSON.stringify({ passes: [{ op: 'bloom', input: 'color', output: 'glow' }] }) + '\n',
  },
)
const other = packBytes(shader)
assert.deepEqual(await local([input(other, 'mist.cvpack')]), shader)
await assert.rejects(
  github(prefix, signal, fixture(catalog('bay', '1.0.0', other), undefined, other)),
  /githubIntegrity/,
)
await assert.rejects(
  github(prefix, signal, async () => new Response('x'.repeat(8 * 1024 * 1024 + 1))),
  /packageSize/,
)
console.log(
  'Release selection, metadata-only update check, dist downloads and integrity checks passed',
)
