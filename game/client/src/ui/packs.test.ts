// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { trail } from './mod'
import { githubSource, localPack } from './packSource'
import { limit, validatePack } from './packs'
import { createUi } from './host'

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

it('restricts GitHub input to HTTPS repository paths and raw JSON', () => {
  const root = 'https://github.com/example/addon'
  const raw = 'https://raw.githubusercontent.com/example/addon'
  expect(githubSource(root)).toEqual({ file: false, url: raw + '/HEAD' })
  expect(githubSource(root + '/tree/main/ui-mod')).toEqual(
    githubSource(raw + '/main/ui-mod/manifest.json'),
  )
  expect(githubSource(root + '/blob/main/demo.json')).toEqual({
    file: true,
    url: raw + '/main/demo.json',
  })
  for (const url of [
    'http://github.com/org/repo',
    'https://github.com.invalid/org/repo',
    raw + '/main/script.js',
    root + '/issues/1',
  ]) {
    expect(() => githubSource(url)).toThrow()
  }
})

it('rejects an oversized local file before reading its contents', async () => {
  const file = new File(['x'.repeat(limit + 1)], 'addon.json')
  await expect(localPack([file], 'mods')).rejects.toThrow()
})
