import { afterEach, expect, it, vi } from 'vitest'
import { archive } from '../../../../shared/cvpack/archive'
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
  await expect(localPack(mod)).resolves.toEqual(trail)
  await expect(localPack(texture)).resolves.toEqual(lagoon)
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
    if (url === 'https://api.github.com/repos/example/addon/git/trees/HEAD?recursive=1')
      return Response.json({ tree: [{ type: 'blob', path: 'demo.cvpack' }] })
    if (url === raw + '/HEAD/demo.cvpack') return new Response(exportPack(trail))
    throw new Error('Unexpected download')
  })
  vi.stubGlobal('fetch', fetch)
  for (const url of [root, root + '/blob/HEAD/demo.cvpack', raw + '/HEAD/demo.cvpack'])
    await expect(githubPack(url, signal)).resolves.toEqual(trail)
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
    'manifest.json': JSON.stringify(lagoon['manifest.json']),
    'ui/theme.json': ' '.repeat(limit) + JSON.stringify(lagoon['ui/theme.json']),
  })
  await expect(localPack(new File([large], 'large.cvpack'))).rejects.toThrow('cv:uiInvalid')
})
