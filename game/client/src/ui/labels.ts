import { translations, type Catalog } from '../../../../shared/cvpack/locales'
import { metadata, type Metadata } from '../../../../shared/cvpack/manifest'
import { localeFile, type Files as Documents } from '../../../../shared/cvpack/source'
import { i18n } from '../i18n'
import type { Files } from './packs'
import type { Ports } from './registry'

// Only immutable installed archives are cached. Changing the UI language
// must not keep a previously resolved name, summary, or Markdown file.
const details = new WeakMap<Documents, Map<string, Metadata>>()
export function info(files: Files) {
  if (!files.source) return
  const locale = i18n.global.locale.value
  const cache = details.get(files.source) ?? new Map<string, Metadata>()
  if (!cache.has(locale)) {
    const value = metadata(files.source, locale)
    if (!value) throw new Error('cv:uiInvalid')
    cache.set(locale, value)
    details.set(files.source, cache)
  }
  return cache.get(locale)
}

// A package owns only its local labels. Render plain text, never Vue/i18n
// expressions supplied by a package. Validate even languages not in use.
function labels(catalogs: Map<string, Catalog>, fallback: string): Ports['labels'] {
  try {
    const { keys, resolve } = translations(catalogs, fallback)
    return Object.fromEntries(
      keys.map((key) => [key, () => resolve(key, i18n.global.locale.value)]),
    )
  } catch {
    throw new Error('cv:uiInvalid')
  }
}

export function packLabels(files: Files) {
  const catalogs = new Map<string, Catalog>()
  for (const path of Object.keys(files)) {
    const locale = localeFile.exec(path)?.[1]
    if (locale) catalogs.set(locale, files[`localization/${locale}.json`]!)
  }
  return labels(catalogs, info(files)?.default_locale ?? 'zh-CN')
}

// Trusted engine documents use the fixed pair of locales in their ABI.
export function localizedLabels(zh: Catalog, en: Catalog) {
  return labels(
    new Map([
      ['zh-CN', zh],
      ['en-US', en],
    ]),
    'zh-CN',
  )
}
