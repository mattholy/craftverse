import { createHash } from 'node:crypto'
import { afterEach, expect, it, vi } from 'vitest'
import { archive, unpack } from '../../../../shared/cvpack/archive'
import { maxBytes } from '../../../../shared/cvpack/source'
import { trail } from './mod'
import { exportPack, githubPack, localPack } from './packSource'
import { activeContent, displayEntries, limit, manifest, validatePack } from './packs'
import { createUi } from './host'
import { resolveThemes } from './theme'

afterEach(() => vi.unstubAllGlobals())

it('accepts SDK UI documents and rejects extra files, wrong kinds and panel collisions', () => {
  validatePack(trail, 'mods')
  expect(() => validatePack(trail, 'textures')).toThrow('cv:uiInvalid')
  const scripted = { ...trail, 'main.js': 'x' }
  expect(() => validatePack(scripted, 'mods')).toThrow('cv:uiInvalid')
  const panels = trail['ui/panels.json'].panels
  const first = panels[0]!
  for (const extra of [first, { ...first, id: 'other:panel:welcome' }]) {
    const files = { ...trail, 'ui/panels.json': { format: 1, panels: [...panels, extra] } }
    expect(() => validatePack(files, 'mods')).toThrow('cv:uiInvalid')
  }
})

it('a valid panel document cannot request a host action outside its grant', () => {
  const files = {
    ...trail,
    'ui/panels.json': {
      format: 1,
      panels: [
        {
          id: 'trail:panel:help',
          target: 'container',
          title: 'title',
          children: [{ type: 'button', action: 'collect', label: 'toggle' }],
        },
      ],
    },
  }
  validatePack(files, 'mods')
  const ui = createUi([files], null)
  expect(ui.problem).toBeDefined()
  expect(ui.registry.list('container')).toEqual([])
})

const theme = (id: string, surface: string) => ({
  'manifest.json': { format: 1, id, type: 'resource', name: id, version: '1.0.0' },
  'ui/theme.json': { format: 1, tokens: { surface } },
})
const lagoon = theme('lagoon', '#102342')

it('round trips a UI mod and theme as individual .cvpack files and rejects a mismatched manifest', async () => {
  const mod = new File([exportPack(trail)], 'mod.cvpack')
  const texture = new File([exportPack(lagoon)], 'texture.cvpack')
  await expect(localPack(mod)).resolves.toMatchObject(trail)
  await expect(localPack(texture)).resolves.toMatchObject(lagoon)
  const wrong = exportPack({ ...trail, 'manifest.json': lagoon['manifest.json'] })
  await expect(localPack(new File([wrong], 'wrong.cvpack'))).rejects.toThrow()
  await expect(localPack(new File([mod], 'mod.json'))).rejects.toThrow()
  await expect(localPack(new File([JSON.stringify(trail)], 'mod.cvpack'))).rejects.toThrow()
  const extra = exportPack({ ...trail, 'ui/theme.json': lagoon['ui/theme.json'] })
  await expect(localPack(new File([extra], 'extra.cvpack'))).rejects.toThrow()
})

it('lists high priority themes first without changing how the world applies them', () => {
  const entries = [lagoon, theme('night', '#121424')].map((files) => ({ files, worlds: ['a'] }))
  const visible = displayEntries(entries, 'textures')
  expect(visible.map(({ files }) => manifest(files).id)).toEqual(['night', 'lagoon'])
  const applied = resolveThemes(activeContent('a', entries).themes)
  expect(applied.sources.surface).toBe('night')
  expect(applied.style['--cv-surface']).toBe('#121424')
})

it('reads a GitHub .cvpack from a repository or direct file and rejects source JSON URLs', async () => {
  const root = 'https://github.com/example/addon'
  const raw = 'https://raw.githubusercontent.com/example/addon'
  const signal = new AbortController().signal
  const fetch = vi.fn<typeof globalThis.fetch>(async (url, options) => {
    expect(options?.credentials).toBe('omit')
    expect(options?.referrerPolicy).toBe('no-referrer')
    const base = 'https://api.github.com/repos/example/addon/'
    const data = exportPack(trail)
    if (url === base + 'releases/latest' || url === base + 'releases/tags/v1.0.0')
      return Response.json({ draft: false, prerelease: false, tag_name: 'v1.0.0' })
    if (url === base + 'contents/index.json?ref=dist')
      return Response.json({
        format: 1,
        id: 'trail',
        versions: {
          '1.0.0': {
            file: 'trail-1.0.0.cvpack',
            size: data.length,
            sha256: createHash('sha256').update(data).digest('hex'),
          },
        },
      })
    if (url === base + 'contents/trail-1.0.0.cvpack?ref=dist') return new Response(data)
    throw new Error('Unexpected download')
  })
  vi.stubGlobal('fetch', fetch)
  for (const url of [
    root,
    root + '/blob/dist/trail-1.0.0.cvpack',
    raw + '/dist/trail-1.0.0.cvpack',
  ])
    await expect(githubPack(url, signal)).resolves.toMatchObject(trail)
  fetch.mockClear()
  for (const url of [
    'http://github.com/org/repo',
    'https://github.com.invalid/org/repo',
    raw + '/main/script.js',
    raw + '/main/manifest.json',
    root + '/blob/main/demo.json',
    root + '/issues/1',
  ]) {
    await expect(githubPack(url, signal)).rejects.toThrow()
  }
  expect(fetch).not.toHaveBeenCalled()
})

it('bounds the archive before reading and limits decoded UI documents before parsing', async () => {
  const file = new File([new Uint8Array(maxBytes + 1)], 'addon.cvpack')
  const read = vi.spyOn(file, 'arrayBuffer')
  await expect(localPack(file)).rejects.toThrow('packageSize')
  expect(read).not.toHaveBeenCalled()
  const large = archive({
    ...(await unpack(exportPack(lagoon))),
    'resources/ui/theme.json': ' '.repeat(limit) + JSON.stringify(lagoon['ui/theme.json']),
  })
  await expect(localPack(new File([large], 'large.cvpack'))).rejects.toThrow('cv:uiInvalid')
})

it('checks the V1 envelope before exposing either view of a mixed package', async () => {
  const { fromDocuments, fields, info, enabled, setEnabled } = await import('./packs')
  const raw = await unpack(exportPack(trail))
  const m = {
    ...JSON.parse(raw['manifest.cv.json']!),
    permission: ['open', 'manage-2'],
    type: ['resource', 'mod'],
    resources: ['theme', 'shader'],
    repo: {},
    config: 'ui/config.json',
  }
  const config = {
    format: 1,
    fields: [
      {
        key: 'amount',
        target: 'bloom.intensity',
        type: 'integer',
        min: 0,
        max: 100,
        default: 80,
        label: { 'zh-CN': '亮度', 'en-US': 'Light' },
      },
    ],
  }
  const files = {
    ...raw,
    'manifest.cv.json': JSON.stringify(m),
    'resources/ui/theme.json': JSON.stringify(lagoon['ui/theme.json']),
    'resources/effects.json': JSON.stringify({
      passes: [{ op: 'bloom', input: 'color', output: 'glow' }],
    }),
    'ui/config.json': JSON.stringify(config),
  }
  const item = { files: fromDocuments(files), worlds: ['a'], settings: { b: { amount: 12 } } }
  expect(fields(item.files)).toEqual(config.fields)
  expect(info(item.files)?.repo).toBeUndefined()
  expect(info(item.files)?.permissions).toEqual([
    'trail:permission:open',
    'trail:permission:manage-2',
  ])
  expect(await unpack(exportPack(item.files))).toEqual(files)
  for (const kind of ['mods', 'textures'] as const)
    expect(displayEntries([item], kind)).toEqual([item])
  setEnabled(item, 'textures', 'b', true)
  expect(enabled(item, 'mods', 'b')).toBe(false)
  expect(activeContent('a', [item]).bloom).toBe(0)
  expect(activeContent('b', [item]).bloom).toBe(0.12)
  expect(activeContent('b', [item]).themes).toHaveLength(1)
  expect(activeContent('b', [item]).mods).toHaveLength(0)
  for (const patch of [
    { id: 'Uppercase' },
    { format: 2 },
    { version: '1.2.3' },
    { icon: undefined },
    { icon: 'assets/../icon.png' },
    { type: ['shader'] },
    { permission: ['Open'] },
    { permission: ['open', 'open'] },
    { permission: ['mod:permission:admin'] },
    { config: undefined },
  ]) {
    expect(() =>
      fromDocuments({ ...files, 'manifest.cv.json': JSON.stringify({ ...m, ...patch }) }),
    ).toThrow()
  }
  expect(() =>
    fromDocuments({
      ...files,
      'manifest.cv.json': '{"id":"other",' + files['manifest.cv.json'].slice(1),
    }),
  ).toThrow()
  expect(() =>
    fromDocuments({ ...files, 'ui/config.json': JSON.stringify(config).replace('80', '101') }),
  ).toThrow()
  expect(() => fromDocuments({ ...files, [m.icon]: 'AA==' })).toThrow()
  expect(() => fromDocuments({ ...files, 'manifest.json': '{}' })).toThrow()
  expect(() =>
    fromDocuments({
      ...files,
      'ui/panels.json': JSON.stringify({ ...trail['ui/panels.json'], id: 'other:ui:backpack' }),
    }),
  ).toThrow()
})

it('validates visibility and column targets and can hide a HUD-only mod', async () => {
  const { fromDocuments } = await import('./packs')
  const raw = await unpack(exportPack(trail))
  raw['manifest.cv.json'] = JSON.stringify({
    ...JSON.parse(raw['manifest.cv.json']!),
    config: 'ui/config.json',
  })
  const single = (target: string) =>
    JSON.stringify({
      format: 1,
      panels: trail['ui/panels.json'].panels.filter((p) => p.target === target),
    })
  raw['ui/panels.json'] = single('hud')
  const field = {
    key: 'display',
    label: { 'zh-CN': '显示', 'en-US': 'Show' },
    type: 'boolean',
    target: 'hud.visible',
    default: true,
  }
  raw['ui/config.json'] = JSON.stringify({ format: 1, fields: [field] })
  const files = fromDocuments(raw)
  const entries = [{ files, worlds: ['a', 'b'], settings: { a: { display: false } } }]
  expect(activeContent('a', entries).mods).toEqual([])
  expect(activeContent('b', entries).mods).toHaveLength(1)
  expect(() => fromDocuments({ ...raw, 'ui/panels.json': single('menu') })).toThrow()
  raw['ui/config.json'] = JSON.stringify({
    format: 1,
    fields: [{ ...field, type: 'integer', target: 'backpack.columns', min: 5, max: 9, default: 6 }],
  })
  expect(() => fromDocuments(raw)).toThrow()
})

it('requires a decodable icon before installing a package and frees the decoded bitmap', async () => {
  const file = new File([exportPack(trail)], 'trail.cvpack')
  const close = vi.fn()
  const decode = vi.fn().mockRejectedValueOnce(new Error('decode')).mockResolvedValue({ close })
  vi.stubGlobal('createImageBitmap', decode)
  await expect(localPack(file)).rejects.toThrow('packageInvalid')
  await expect(localPack(file)).resolves.toMatchObject(trail)
  expect(close).toHaveBeenCalledOnce()
})
