// Exercise the browser package loader against deterministic GitHub responses.
// The real installation and engine validation run in test-panel and panel::packs.
import assert from 'node:assert/strict'
import { globSync, readFileSync } from 'node:fs'
import { filesFor, packBytes } from './panel-fixtures.mjs'
import { github, local, validSource } from '../shared/cvpack/source.ts'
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
const raw = 'https://raw.githubusercontent.com/team/repo/main/'
const signal = new AbortController().signal
let calls = 0
const download = async (url, opts) => {
  assert.equal(opts.credentials, 'omit')
  assert.equal(opts.referrerPolicy, 'no-referrer')
  calls++
  if (url === api + 'git/trees/main?recursive=1')
    return Response.json({
      tree: ['bay/bay.cvpack', 'bay/data.json', 'other/demo.cvpack'].map((path) => ({
        type: 'blob',
        path,
      })),
    })
  if (url === raw + 'bay/bay.cvpack') return new Response(portable)
  if (url === raw + 'bay.cvpack') return new Response(portable)
  if (url === api + 'releases/latest' || url === api + 'releases/tags/v1.2.3')
    return Response.json({ assets: [{ id: 23, name: 'bay.cvpack', size: portable.length }] })
  if (url === api + 'releases/assets/23') {
    assert.equal(opts.headers.Accept, 'application/octet-stream')
    return new Response(portable)
  }
  if (url === api + 'git/trees/HEAD?recursive=1') return Response.json({ tree: [] })
  throw new Error('Unexpected URL ' + url)
}
for (const url of [
  raw + 'bay.cvpack',
  prefix + '/blob/main/bay.cvpack',
  prefix + '/tree/main/bay',
  raw + 'bay/bay.cvpack',
  prefix,
  prefix + '/releases',
  prefix + '/releases/latest',
  prefix + '/releases/tag/v1.2.3',
  prefix + '/releases/download/v1.2.3/bay.cvpack',
  prefix + '/releases/latest/download/bay.cvpack',
]) {
  assert.ok(validSource(url))
  assert.deepEqual(await github(url, signal, download), files)
}
const count = calls
for (const url of [
  'http://github.com/team/repo',
  'https://github.com.invalid/team/repo',
  prefix + '/releases/download/v1.2.3/bay.wasm',
  prefix + '/releases/download/v1.2.3/bay.zip',
  prefix + '/releases/latest/download/bay.zip',
  prefix + '/blob/main/bay.zip',
  raw + 'bay.zip',
  prefix + '/blob/main/bay.json',
  raw + 'bay/manifest.json',
  'https://user:pass@github.com/team/repo',
  'https://@github.com/team/repo',
  'https://github.com:443/team/repo',
  'https://raw.githubusercontent.com/team/repo/main//file.cvpack',
  raw + 'bay.cvpack?token=secret',
  raw + 'bay.cvpack#',
  prefix + '?',
  prefix + '#readme',
  prefix + '/tree/../releases',
  prefix + '/tree/main/%2e%2e/file',
  prefix + '/tree/main/\\private',
]) {
  assert.equal(validSource(url), false)
  await assert.rejects(github(url, signal, download))
}
assert.equal(count, calls)
const shader = filesFor(
  'mist',
  { type: ['resource'], resources: ['shader'], name: 'Mist' },
  {
    'resources/effects.json':
      JSON.stringify({ passes: [{ op: 'bloom', input: 'color', output: 'glow' }] }) + '\n',
  },
)
assert.deepEqual(await local([input(packBytes(shader), 'mist.cvpack')]), shader)
assert.deepEqual(
  await github(prefix, signal, async (url) => {
    if (url === api + 'git/trees/HEAD?recursive=1')
      return Response.json({ tree: [{ type: 'blob', path: 'mist.cvpack' }] })
    assert.equal(url, 'https://raw.githubusercontent.com/team/repo/HEAD/mist.cvpack')
    return new Response(packBytes(shader))
  }),
  shader,
)
await assert.rejects(github(prefix + '/tree/main', signal, download))
await assert.rejects(github(prefix + '/tree/main/empty', signal, download))
await assert.rejects(
  github(prefix, signal, async () =>
    Response.json({ tree: [{ type: 'blob', path: '../bad.cvpack' }] }),
  ),
)
await assert.rejects(
  github(prefix + '/releases/latest', signal, async () =>
    Response.json({
      assets: [
        { id: 1, name: 'a.cvpack' },
        { id: 2, name: 'b.cvpack' },
      ],
    }),
  ),
)
await assert.rejects(github(prefix + '/releases/download/v1.2.3/other.cvpack', signal, download))
await assert.rejects(
  github(raw + 'bay.cvpack', signal, async () => new Response('x'.repeat(8 * 1024 * 1024 + 1))),
  /packageSize/,
)
console.log(
  'Shared .cvpack loader preserved SDK files and mocked GitHub repository, tag and release bytes',
)
