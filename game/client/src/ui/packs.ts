import { i18n } from '../i18n'
import validate from 'virtual:cv-manifest-schema'
import validPanels from 'virtual:cv-ui-schema'
import { localizedLabels } from './labels'
import { trail } from './mod'
import { resolveThemes } from './theme'

export type Section = 'mods' | 'textures'
export interface Files {
  'manifest.json': { id: string; name: string; version: string; type: string; license?: string }
  'ui/theme.json'?: unknown
  'ui/panels.json'?: unknown
  'localization/zh-CN.json'?: Record<string, string>
  'localization/en-US.json'?: Record<string, string>
}
export const paths = {
  mods: ['manifest.json', 'ui/panels.json', 'localization/zh-CN.json', 'localization/en-US.json'],
  textures: ['manifest.json', 'ui/theme.json'],
}
export const limit = 256 * 1024
export const size = (files: Files) => new Blob([JSON.stringify(files)]).size
export const libraryKey = 'craftverse.ui.packages.1'
export const manifest = (files: Files) => files['manifest.json']
export const layer = (files: Files) => ({
  owner: manifest(files).id,
  raw: JSON.stringify(files['ui/theme.json']),
})
export function section(files: Files): Section {
  return manifest(files).type === 'mod' ? 'mods' : 'textures'
}
export function validatePack(files: Files, expected: Section) {
  const m = manifest(files)
  if (
    !validate(m) ||
    m.name.length > 96 ||
    !m.name.trim() ||
    m.id.length > 64 ||
    m.type !== (expected === 'mods' ? 'mod' : 'resource') ||
    Object.keys(m).some(
      (k) => !['format', 'id', 'name', 'version', 'type', 'license'].includes(k),
    ) ||
    Object.keys(files).some((k) => !paths[expected].includes(k)) ||
    size(files) > limit
  )
    throw new Error('cv:uiInvalid')
  if (expected === 'mods') {
    const doc = files['ui/panels.json'] as { panels: { id: string }[] }
    if (
      !validPanels(doc) ||
      new Blob([JSON.stringify(doc)]).size > 32768 ||
      doc.panels.some((panel) => panel.id.split(':')[0] !== m.id) ||
      new Set(doc.panels.map((panel) => panel.id)).size !== doc.panels.length
    )
      throw new Error('cv:uiInvalid')
    const zh = files['localization/zh-CN.json']
    const en = files['localization/en-US.json'] ?? {}
    if (
      !zh ||
      typeof zh !== 'object' ||
      typeof en !== 'object' ||
      Array.isArray(zh) ||
      Array.isArray(en)
    )
      throw new Error('cv:uiInvalid')
    localizedLabels(zh, en)
  } else if (resolveThemes([layer(files)]).rejected.length) throw new Error('cv:uiInvalid')
}

export interface Entry {
  files: Files
  worlds: string[]
}
// Themes are applied from first to last. Show the highest priority first,
// without changing storage order or the order of mod panel registration.
export function displayEntries(entries: Entry[], kind: Section) {
  const matches = entries.filter((entry) => section(entry.files) === kind)
  return kind === 'textures' ? matches.reverse() : matches
}
export function library(): Entry[] {
  const raw = localStorage.getItem(libraryKey)
  if (!raw) {
    // Adopt existing per-world choices only when initializing the first library.
    const worlds = Object.keys(localStorage).flatMap((key) => {
      const match = /^craftverse\.world\.([0-9a-f-]{36})\.trail$/.exec(key)
      return match && localStorage.getItem(key) === '1' ? [match[1]!] : []
    })
    return [{ files: trail, worlds }]
  }
  const entries: Entry[] = JSON.parse(raw)
  for (const { files, worlds } of entries) {
    validatePack(files, section(files))
    if (!Array.isArray(worlds) || !worlds.every((id) => typeof id === 'string'))
      throw new Error('cv:uiInvalid')
  }
  return entries
}
// Re-read inside the lock so another tab's installation or world choice survives.
export function updateLibrary(change: (entries: Entry[]) => void) {
  return navigator.locks.request(libraryKey, () => {
    const entries = library()
    change(entries)
    localStorage.setItem(libraryKey, JSON.stringify(entries))
    return entries
  })
}
export function forgetContent(id: string) {
  localStorage.removeItem('craftverse.world.' + id + '.trail')
  if (!localStorage.getItem(libraryKey)) return
  return updateLibrary((entries) => {
    for (const entry of entries) entry.worlds = entry.worlds.filter((world) => world !== id)
  })
}
export function activeContent(id: string, entries: Entry[]) {
  const active = entries.filter((entry) => entry.worlds.includes(id)).map((entry) => entry.files)
  return {
    mods: active.filter((files) => section(files) === 'mods'),
    themes: active.filter((files) => section(files) === 'textures').map(layer),
  }
}
export const panelCount = (files: Files) =>
  (files['ui/panels.json'] as { panels: unknown[] }).panels.length
export const tokenCount = (files: Files) =>
  Object.keys((files['ui/theme.json'] as { tokens: object }).tokens).length

export function displayName(files: Files) {
  const en =
    i18n.global.locale.value === 'en-US' ? files['localization/en-US.json']?.title : undefined
  return en ?? files['localization/zh-CN.json']?.title ?? manifest(files).name
}

export function replacesBackpack(files: Files) {
  return (files['ui/panels.json'] as { panels: { replace?: string }[] } | undefined)?.panels.some(
    (panel) => panel.replace !== undefined,
  )
}
