import { createHash } from 'node:crypto'
import { globSync, readFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import { resolve } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { pack } from '../../library'
import { catalog } from '../catalog'
import {
  installGithub,
  installedShaders,
  installLocal,
  loadInstalled,
  validSource,
  type Requirement,
} from './installedPacks'

const records = new Map<string, Blob>()
vi.mock('../catalog', () => ({ catalog: vi.fn() }))
beforeEach(() => {
  vi.stubGlobal('indexedDB', {})
  records.clear()
  vi.mocked(catalog).mockImplementation(async (_name, _mode, run) => {
    const rows = records.entries()
    const cursor = {
      get result() {
        const next = rows.next()
        if (next.done) return null
        const [key, value] = next.value
        return { key, value, continue: () => cursor.onsuccess() }
      },
      onsuccess: () => {},
    }
    const req = run({
      get: (key: string) => ({ result: records.get(key) }),
      put: (value: Blob, key: string) => records.set(key, value),
      openCursor: () => cursor,
      transaction: {
        abort: () => {
          throw new Error()
        },
      },
    } as unknown as IDBObjectStore)
    cursor.onsuccess()
    return req.result
  })
})
afterEach(() => vi.unstubAllGlobals())

const hash = (value: object) => createHash('sha256').update(JSON.stringify(value)).digest('hex')
const { cvpack: zip }: { cvpack(data: Record<string, string | Buffer>): Uint8Array<ArrayBuffer> } =
  createRequire(import.meta.url)('../../../../scripts/cvpack-fixture.mjs')
// Exercise the distribution format while comparing the independent host's
// exact internal registration bytes, including original data-file whitespace.
const icon = readFileSync(resolve(import.meta.dirname, '../../../builtin/trail/icon.png'))
function cvpack(data: Record<string, string>) {
  const { 'manifest.json': text, ...files } = data
  if (!text?.startsWith('{')) return zip({ 'manifest.cv.json': text! })
  const { type, version, ...m } = JSON.parse(text)
  delete m.graph
  const resource = type !== 'mod'
  const doc = {
    ...m,
    version: version.split('.').map(Number),
    type: [resource ? 'resource' : 'mod'],
    short_desc: m.name,
    icon: 'assets/icon.png',
    ...(resource ? { resources: [type === 'shader' ? 'shader' : 'textures'] } : {}),
  }
  return zip({
    'manifest.cv.json': JSON.stringify(doc),
    'assets/icon.png': icon,
    ...Object.fromEntries(
      Object.entries(files).map(([k, v]) => [resource ? 'resources/' + k : k, v]),
    ),
  })
}
const archive = (data: Record<string, string>) => [new File([cvpack(data)], 'download.cvpack')]

test.each(['bay', 'salt-coast'])(
  'local %s matches normalized server bytes and verifies each read',
  async (name) => {
    const cwd = resolve(import.meta.dirname, '../../../../tests/fixtures/packs', name)
    const { digest, ...internal } = pack(cwd)
    expect(hash(internal)).toBe(digest)
    const m = JSON.parse(internal.manifest)
    internal.manifest = JSON.stringify({
      format: 1,
      id: m.id,
      name: m.name,
      version: m.version,
      type: 'mod',
      dependencies: m.dependencies,
    })
    const expected = { ...internal, digest: hash(internal) }
    const { id, version } = JSON.parse(expected.manifest)
    const req: Requirement = { kind: 'mod', id, version, digest: expected.digest }
    const files = archive(
      Object.fromEntries(
        globSync('**/*.json', { cwd })
          .reverse()
          .map((path) => [path, readFileSync(resolve(cwd, path), 'utf8')]),
      ),
    )
    await installLocal(req, files)
    expect(await loadInstalled(req)).toEqual({ kind: 'mod', pack: expected })
    for (const patch of [{ version: '1.2.3' }, { id: 'other' }, { digest: '0'.repeat(64) }]) {
      await expect(installLocal({ ...req, ...patch }, files)).rejects.toThrow('cv:serverPacks')
      expect(await loadInstalled({ ...req, ...patch })).toBeUndefined()
    }
    const raw = JSON.parse(await records.get(req.digest)!.text())
    raw['manifest.json'] += ' '
    records.set(req.digest, new Blob([JSON.stringify(raw)]))
    expect(await loadInstalled(req)).toBeUndefined()
    await installLocal(req, files)
    expect(await loadInstalled(req)).toEqual({ kind: 'mod', pack: expected })
  },
)

test('rejects executable, extra and oversize inputs without writing', async () => {
  const manifest = JSON.stringify({
    format: 1,
    type: 'mod',
    id: 'ink',
    version: '1.0.0',
    name: 'Ink',
    script: { entry: 'scripts/main.wasm', capabilities: [] },
  })
  const files = { 'data/workshop.json': '{}' }
  const req: Requirement = {
    kind: 'mod',
    id: 'ink',
    version: '1.0.0',
    digest: hash({ manifest, files }),
  }
  for (const input of [
    archive({ 'manifest.json': manifest, ...files }),
    archive({ 'manifest.json': manifest, 'scripts/main.wasm': '{}' }),
    archive({ 'manifest.json': 'x'.repeat(8 * 1024 * 1024) }),
  ])
    await expect(installLocal(req, input)).rejects.toThrow('cv:serverPacks')
  expect(records.size).toBe(0)
})

test('colors sort by stable ID and distinct versions coexist without player preferences', async () => {
  const id = 'meadow:resource:sunset'
  const versions = ['1.0.0', '2.0.0']
  const colors = { 'ink:block:clay': [0, 16, 255], 'ink:block:sand': [12, 34, 56] }
  const requests = versions.map(
    (version): Requirement => ({
      kind: 'resource',
      id,
      version,
      digest: hash({ id, version, colors }),
    }),
  )
  for (const req of requests) {
    const data = {
      id,
      version: req.version,
      colors: Object.fromEntries(Object.entries(colors).reverse()),
    }
    const resource = (body: object, patch: object = {}) =>
      archive({
        'manifest.json': JSON.stringify({
          format: 1,
          type: 'resource',
          id: 'meadow',
          name: 'Sunset',
          version: req.version,
          ...patch,
        }),
        'resource.json': JSON.stringify(body),
      })
    await installLocal(req, resource(data))
    await expect(installLocal(req, resource({ ...data, enabled: true }))).rejects.toThrow(
      'cv:serverPacks',
    )
    for (const patch of [{ id: 'wrong' }, { version: '9.0.0' }, { type: 'mod' }])
      await expect(installLocal(req, resource(data, patch))).rejects.toThrow('cv:serverPacks')
    const invalid = { ...data, colors: { 'ink:block:clay': [0, 1, 256] } }
    await expect(
      installLocal({ ...req, digest: hash(invalid) }, resource(invalid)),
    ).rejects.toThrow('cv:serverPacks')
  }
  expect(records.size).toBe(2)
  for (const req of requests) expect(await loadInstalled(req)).toEqual({ kind: 'resource', colors })
})

test('resource and shader pins match the dedicated server fixtures', async () => {
  // Same bytes as panel/backend/packs.rs. The color map is sorted, the
  // effect graph and manifest retain their original JSON representation.
  const version = '1.0.0'
  const colors = { 'coast:block:ice': [70, 32, 64], 'coast:block:crust': [20, 70, 128] }
  const resource: Requirement = {
    kind: 'resource',
    id: 'isle:resource:dawn',
    version,
    digest: '6a93b51e369486898e2c000cde0408bcb39dd8a541d33a95135960d87586dd7c',
  }
  await installLocal(
    resource,
    archive({
      'manifest.json': JSON.stringify({
        format: 1,
        id: 'isle',
        name: 'Dawn',
        version,
        type: 'resource',
      }),
      'resource.json': JSON.stringify({ version, id: resource.id, colors }),
    }),
  )
  expect(await loadInstalled(resource)).toEqual({ kind: 'resource', colors })
  const shader: Requirement = {
    kind: 'shader',
    id: 'dawn',
    version,
    digest: 'd3a2f24bd256b2b49916ca666c119ba38a27cd530857fb8ddd41aac36c3d5763',
  }
  const effects = '{"passes":[{"op":"bloom","input":"color","output":"glow"}]}'
  await installLocal(
    shader,
    archive({
      'manifest.json':
        '{"format":1,"id":"dawn","name":"Dawn","version":"1.0.0","type":"shader","graph":"effects.json"}',
      'effects.json': effects,
    }),
  )
  expect(await loadInstalled(shader)).toEqual({ kind: 'shader', effects })
})

const shader = {
  format: 1,
  type: 'shader',
  id: 'mist',
  version: '0.1.0',
  name: 'Mist',
  graph: 'effects.json',
}
const manifest = JSON.stringify({
  format: 1,
  id: shader.id,
  name: shader.name,
  version: shader.version,
  type: shader.type,
  graph: shader.graph,
})
const bloom = { op: 'bloom', input: 'color', output: 'glow' }
const effect = JSON.stringify({ passes: [bloom] }) + '\n'
test('pre-join preferences list only verified local shaders, once per ID, without creating a library', async () => {
  vi.stubGlobal('indexedDB', { databases: async () => [] })
  vi.mocked(catalog).mockClear()
  expect(await installedShaders()).toEqual([])
  expect(catalog).not.toHaveBeenCalled()
  vi.stubGlobal('indexedDB', { databases: async () => [{ name: 'craftverse-multiplayer-packs' }] })
  const add = (id: string, version: string, effects: string, digest?: string) => {
    const data = JSON.stringify({ ...shader, id, version })
    const key = digest ?? hash({ manifest: data, effects })
    records.set(key, new Blob([JSON.stringify({ 'manifest.json': data, 'effects.json': effects })]))
  }
  add('mist', '1.0.0', effect)
  add('mist', '2.0.0', effect)
  add('dawn', '1.0.0', effect)
  add('invalid', '1.0.0', '{}')
  add('tampered', '1.0.0', effect, 'f'.repeat(64))
  records.set('broken', new Blob(['{']))
  expect(await installedShaders()).toEqual(['dawn', 'mist'])
  expect(catalog).toHaveBeenCalledWith('multiplayer-packs', 'readonly', expect.any(Function))
})

function requirement(effects: string): Requirement {
  return {
    kind: 'shader',
    id: shader.id,
    version: shader.version,
    digest: hash({ manifest, effects }),
  }
}
test('shader graph mirrors the single 4096-byte renderer pass', async () => {
  for (const effects of [
    JSON.stringify({ passes: [bloom, bloom] }),
    JSON.stringify({ passes: [{ ...bloom, op: 'script' }] }),
    JSON.stringify({ passes: [{ ...bloom, settings: {} }] }),
    JSON.stringify({ passes: [bloom], code: '' }),
    ' '.repeat(4096) + effect,
  ]) {
    await expect(
      installLocal(
        requirement(effects),
        archive({ 'manifest.json': manifest, 'effects.json': effects }),
      ),
    ).rejects.toThrow('cv:serverPacks')
  }
  const req = requirement(effect)
  await installLocal(req, archive({ 'manifest.json': manifest, 'effects.json': effect }))
  expect(await loadInstalled(req)).toEqual({ kind: 'shader', effects: effect })
})

test('GitHub downloads are explicit, cancellable and verified before storage', async () => {
  const url = 'https://github.com/team/game'
  const req = { ...requirement(effect), github: url }
  const signal = new AbortController().signal
  let attempt = 0
  const fetch = vi.fn(async (url: string) => {
    const root = 'https://api.github.com/repos/team/game/'
    if (url === root + 'releases/tags/v0.1.0') {
      if (!attempt++) return new Response(null, { status: 404 })
      return Response.json({ draft: false, prerelease: false, tag_name: 'v0.1.0' })
    }
    const data = cvpack({
      'manifest.json': manifest,
      'effects.json': attempt === 2 ? effect.trim() : effect,
    })
    if (url === root + 'contents/index.json?ref=dist')
      return Response.json({
        format: 1,
        id: 'mist',
        versions: {
          '0.1.0': {
            file: 'mist-0.1.0.cvpack',
            size: data.length,
            sha256: createHash('sha256').update(data).digest('hex'),
          },
        },
      })
    expect(url).toBe(root + 'contents/mist-0.1.0.cvpack?ref=dist')
    return new Response(data)
  })
  vi.stubGlobal('fetch', fetch)
  expect(validSource(url)).toBe(true)
  await expect(installGithub({ ...req, github: url + '?token=secret' }, signal)).rejects.toThrow(
    'cv:serverPacks',
  )
  await expect(installGithub(req, AbortSignal.abort())).rejects.toMatchObject({
    name: 'AbortError',
  })
  expect(fetch).not.toHaveBeenCalled()
  await expect(installGithub(req, signal)).rejects.toThrow('cv:packDownload')
  await expect(installGithub(req, signal)).rejects.toThrow('cv:serverPacks')
  expect(records.size).toBe(0)
  await installGithub(req, signal)
  expect(await loadInstalled(req)).toEqual({ kind: 'shader', effects: effect })
  expect(fetch).toHaveBeenCalledTimes(7)
  expect(await records.get(req.digest)!.text()).not.toContain('github')
})

test('quota failures keep other records and allow reinstalling the same digest', async () => {
  const req = requirement(effect)
  const files = archive({ 'manifest.json': manifest, 'effects.json': effect })
  const full = Object.defineProperty(new Blob(), 'size', { value: 64 * 1024 * 1024 })
  records.set('other', full)
  await expect(installLocal(req, files)).rejects.toThrow('cv:packStorage')
  expect(records.get('other')).toBe(full)
  records.clear()
  records.set(req.digest, full)
  await installLocal(req, files)
  expect(await loadInstalled(req)).toEqual({ kind: 'shader', effects: effect })
})
