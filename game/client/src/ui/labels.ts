import { i18n } from '../i18n'
import type { Ports } from './registry'

// A package owns only its local labels. Render plain text, never Vue/i18n
// expressions supplied by a package. Missing translations use Simplified Chinese.
export function localizedLabels(
  zh: Record<string, string>,
  en: Record<string, string>,
): Ports['labels'] {
  const keys = Object.keys(zh)
  if (keys.length > 2048 || Object.keys(en).some((key) => !Object.hasOwn(zh, key)))
    throw new Error('cv:uiInvalid')
  return Object.fromEntries(
    keys.map((key) => {
      const fallback = zh[key]!
      const translated = Object.hasOwn(en, key) ? en[key]! : fallback
      if (
        !/^[a-z][a-z0-9_]{0,47}$/.test(key) ||
        [fallback, translated].some(
          (value) => typeof value !== 'string' || !value.trim() || value.length > 256,
        )
      )
        throw new Error('cv:uiInvalid')
      return [key, () => (i18n.global.locale.value === 'en-US' ? translated : fallback)]
    }),
  )
}
