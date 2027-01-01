import { createI18n } from 'vue-i18n'
import { preferences } from './settings'
import zh from '../../localization/zh-CN.json'
import en from '../../localization/en-US.json'

const messages = { 'zh-CN': zh, 'en-US': en }
type Locale = keyof typeof messages
type Catalog = Omit<typeof zh, 'cli'>
type Key = { [G in keyof Catalog]: `${G}.${keyof Catalog[G] & string}` }[keyof Catalog]
type Params = Record<string, string | number | Message>
export interface Message {
  key: Key
  params?: Params
}

const keyNames: Record<string, string> = {
  Control: 'Ctrl',
  ArrowUp: '↑',
  ArrowLeft: '←',
  ArrowDown: '↓',
  ArrowRight: '→',
}
export function keyName(code: string) {
  return code === 'Space' ? t('settings.space') : (keyNames[code] ?? code.replace(/^Key/, ''))
}

export function selectLocale(preferences: readonly string[]): Locale {
  const locales = Object.keys(messages) as Locale[]
  for (const tag of preferences) {
    const normalized = tag.toLowerCase().replaceAll('_', '-')
    const language = normalized.split('-')[0]
    const match =
      locales.find((code) => code.toLowerCase() === normalized) ??
      locales.find((code) => code.split('-')[0] === language)
    if (match) return match
  }
  return 'zh-CN'
}

export const i18n = createI18n({
  legacy: false,
  globalInjection: false,
  locale: 'zh-CN',
  fallbackLocale: 'zh-CN',
  messages,
})

export function syncLocale() {
  applyLocale(preferences().language)
}

export function applyLocale(language: ReturnType<typeof preferences>['language']) {
  const locale =
    language !== 'auto'
      ? language
      : selectLocale(navigator.languages?.length ? navigator.languages : [navigator.language || ''])
  i18n.global.locale.value = locale
  document.documentElement.lang = locale
  document.title = t('app.name')
}

// Keep pending and completed notices translatable when browser preferences change.
export const msg = (key: Key, params?: Params): Message => ({ key, params })
export function t(value: Key | Message, params?: Params): string {
  const message = typeof value === 'string' ? msg(value, params) : value
  const args: Record<string, string | number> = {}
  for (const [k, v] of Object.entries(message.params ?? {})) {
    args[k] = typeof v === 'object' ? t(v) : typeof v === 'number' ? i18n.global.n(v) : v
  }
  return i18n.global.t(message.key, args)
}

// Workers, generated bindings and Rust/WASM send cv:<code>[:<value>].
// Browser/driver diagnostics stay in the console, never used as translation keys.
export function failure(error: unknown): Message {
  const raw = error instanceof Error ? error.message : String(error)
  const match = /^cv:([a-zA-Z]+)(?::([\s\S]*))?$/.exec(raw)
  if (match && Object.hasOwn(zh.errors, match[1]!)) {
    const code = match[1] as keyof typeof zh.errors
    if (match[2] && !zh.errors[code].includes('{value}')) console.debug(raw)
    return msg(`errors.${code}`, { value: match[2] ?? '' })
  }
  console.debug(error)
  return msg('errors.unknown')
}
