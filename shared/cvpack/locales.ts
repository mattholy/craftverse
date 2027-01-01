// Keep localization independent of the host's current UI language. In
// particular, package locks must be reproducible by the dedicated server.
export type Catalog = Record<string, string>
export type LocalizedText = string | Catalog

export function localized(value: LocalizedText, locale: string, fallback: string): string {
  if (typeof value === 'string') return value
  for (const key of [locale, locale.split('-')[0]!, fallback])
    if (Object.hasOwn(value, key)) return value[key]!
  throw new Error('packageInvalid')
}

export function translations(catalogs: Map<string, Catalog>, fallback: string) {
  const base = catalogs.get(fallback)
  if (!base || Object.keys(base).length > 2048) throw new Error('packageInvalid')
  for (const catalog of catalogs.values()) {
    if (!catalog || typeof catalog !== 'object' || Array.isArray(catalog))
      throw new Error('packageInvalid')
    for (const [key, value] of Object.entries(catalog)) {
      if (
        !/^[a-z][a-z0-9_]{0,47}$/.test(key) ||
        !Object.hasOwn(base, key) ||
        typeof value !== 'string' ||
        !value.trim() ||
        value.length > 256
      )
        throw new Error('packageInvalid')
    }
  }
  const keys = Object.keys(base).sort()
  function resolve(key: string, locale: string) {
    for (const tag of [locale, locale.split('-')[0]!]) {
      const catalog = catalogs.get(tag)
      if (catalog && Object.hasOwn(catalog, key)) return catalog[key]!
    }
    return base![key]!
  }
  return { keys, resolve }
}
