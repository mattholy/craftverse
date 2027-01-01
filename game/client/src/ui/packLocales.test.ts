import { afterEach, expect, it } from 'vitest'
import { archive, unpack } from '../../../../shared/cvpack/archive'
import { metadata, normalize, readManifest } from '../../../../shared/cvpack/manifest'
import { i18n } from '../i18n'
import { packLabels } from './labels'
import { trail } from './mod'
import { exportPack, localPack } from './packSource'
import { displayName, fromDocuments, info, manifest } from './packs'

const key = 'manifest.cv.json'
const fallback = 'localization/fr-FR.json'
const current = i18n.global.locale.value
afterEach(() => {
  i18n.global.locale.value = current
})

async function fixture() {
  const raw = await unpack(exportPack(trail))
  const m = {
    ...JSON.parse(raw[key]!),
    default_locale: 'fr-FR',
    name: { 'fr-FR': 'Sac', en: 'Pack' },
    short_desc: { 'fr-FR': 'Inventaire' },
    long_desc: { 'fr-FR': 'docs/fr.md', 'en-US': 'docs/en.md' },
  }
  raw[key] = JSON.stringify(m)
  raw['docs/fr.md'] = '# Instructions'
  raw['docs/en.md'] = '# Getting started'
  raw[fallback] = JSON.stringify({
    ...trail['localization/zh-CN.json'],
    title: 'Sac à dos',
    usage: 'Capacité',
  })
  delete raw['localization/zh-CN.json']
  raw['localization/en.json'] = JSON.stringify({ title: 'Backpack', usage: 'Used' })
  raw['localization/en-US.json'] = JSON.stringify({ title: 'Gear' })
  return { raw, m }
}

it('uses the package default per field and per UI label, including after a live language change', async () => {
  const { raw } = await fixture()
  i18n.global.locale.value = 'zh-CN'
  const files = await localPack(new File([archive(raw)], 'trail.cvpack'))
  const labels = packLabels(files)
  expect(displayName(files)).toBe('Sac')
  expect(info(files)?.description).toBe('# Instructions')
  expect(labels.title!()).toBe('Sac à dos')
  expect(labels.usage!()).toBe('Capacité')
  i18n.global.locale.value = 'en-US'
  expect(displayName(files)).toBe('Pack')
  expect(info(files)).toMatchObject({ short_desc: 'Inventaire', description: '# Getting started' })
  expect(labels.title!()).toBe('Gear')
  expect(labels.usage!()).toBe('Used')
  expect(manifest(files).name).toBe('Sac')
  i18n.global.locale.value = 'zh-CN'
  expect(displayName(files)).toBe('Sac')
  expect(await unpack(exportPack(files))).toEqual(raw)
})

it('validates every language and Markdown file before installation, even when not displayed', async () => {
  const { raw, m } = await fixture()
  for (const field of ['name', 'short_desc', 'long_desc']) {
    for (const value of [
      { en: m[field]['fr-FR'] },
      { ...m[field], zh_CN: 'x' },
      { ...m[field], en: '  ' },
      {},
      [],
    ]) {
      expect(() =>
        readManifest({ ...raw, [key]: JSON.stringify({ ...m, [field]: value }) }),
      ).toThrow()
    }
  }
  for (const tag of [undefined, null, 'fr-fr', 'fr', 'de-DE']) {
    expect(() =>
      readManifest({ ...raw, [key]: JSON.stringify({ ...m, default_locale: tag }) }),
    ).toThrow()
  }
  const rejected: Record<string, string>[] = [
    { [key]: raw[key]!.replace('"en":"Pack"', '"en":"Pack","\\u0065n":"Again"') },
    { 'docs/en.md': ' ' },
    { 'docs/en.md': 'X'.repeat(128 * 1024 + 1) },
    { [fallback]: '{"title":"Titre"}' },
    { 'localization/en-US.json': '{"title":"Title","title":"Again"}' },
    { 'localization/en-US.json': '{"extra":"Missing from the default language"}' },
  ]
  for (const invalid of rejected) expect(() => fromDocuments({ ...raw, ...invalid })).toThrow()
  delete raw[fallback]
  expect(() => fromDocuments(raw)).toThrow()
})

it('uses the default name and deterministic localized gameplay documents for network verification', async () => {
  const { raw } = await fixture()
  raw[fallback] = '{"usage":"Capacité","title":"Sac"}'
  const normalized = normalize(raw)
  expect(normalized['localization/zh-CN.json']).toBe('{"title":"Sac","usage":"Capacité"}')
  expect(normalized['localization/en-US.json']).toBe('{"title":"Gear","usage":"Used"}')
  expect(normalized[fallback]).toBeUndefined()
  expect(normalized['docs/en.md']).toBeUndefined()
  expect(metadata(raw, 'en-US')?.name).toBe('Pack')
  expect(JSON.parse(normalized['manifest.json']!).name).toBe('Sac')
  expect(normalize(raw)).toEqual(normalized)
  delete raw[fallback]
  expect(() => normalize(raw)).toThrow()
})

it('accepts static strings mixed with translated metadata without requiring empty resource catalogs', async () => {
  const { raw, m } = await fixture()
  const resource = {
    [key]: JSON.stringify({
      ...m,
      type: ['resource'],
      resources: ['theme'],
      name: 'Shared',
      long_desc: 'docs/fr.md',
    }),
    [m.icon]: raw[m.icon]!,
    'docs/fr.md': '# Shared',
    'resources/ui/theme.json': '{"format":1,"tokens":{"accent":"#CCEEFF","radius":4}}',
  }
  expect(info(fromDocuments(resource))).toMatchObject({
    name: 'Shared',
    short_desc: 'Inventaire',
    description: '# Shared',
  })
})
