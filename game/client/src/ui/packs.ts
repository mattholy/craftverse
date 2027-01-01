import {
  configFields,
  defaultName,
  descriptionPaths,
  parseDocument,
  readManifest,
  type Field,
} from '../../../../shared/cvpack/manifest'
import { localeFile, type Files as Documents } from '../../../../shared/cvpack/source'
import { i18n } from '../i18n'
import validate from 'virtual:cv-manifest-schema'
import validPanels from 'virtual:cv-ui-schema'
import { info, packLabels } from './labels'
import { trail } from './mod'
import { resolveThemes } from './theme'

export type Section = 'mods' | 'textures'
export interface Files {
  source?: Documents
  'manifest.json': { id: string; name: string; version: string; type: string; license?: string }
  'ui/theme.json'?: unknown
  'ui/panels.json'?: unknown
  [path: `localization/${string}.json`]: Record<string, string> | undefined
}
function supportsFile(section: Section, path: string) {
  return section === 'mods'
    ? path === 'ui/panels.json' || localeFile.test(path)
    : path === 'ui/theme.json'
}
export const limit = 256 * 1024
export const size = (files: Files) => new Blob([JSON.stringify(files.source ?? files)]).size
export const packKey = (files: Files) => manifest(files).id + '@' + manifest(files).version
export { info }
export function fieldSection(field: Field): Section {
  return field.target === 'bloom.intensity' ? 'textures' : 'mods'
}
export function fields(files: Files): Field[] {
  return configFields(files.source?.['ui/config.json'])
}
export function values(entry: Entry, world: string): Record<string, number | boolean> {
  const settings = entry.settings?.[world]
  return Object.fromEntries(
    fields(entry.files).map((f) => {
      const value = settings?.[f.key] ?? f.default
      if (
        f.type === 'integer'
          ? typeof value !== 'number' ||
            !Number.isInteger(value) ||
            value < f.min! ||
            value > f.max!
          : typeof value !== 'boolean'
      )
        throw new Error('cv:uiInvalid')
      return [f.key, value]
    }),
  )
}
export function hasSection(files: Files, kind: Section) {
  return kind === 'mods'
    ? section(files) === 'mods'
    : section(files) === 'textures' ||
        !!files['ui/theme.json'] ||
        !!files.source?.['resources/effects.json']
}
export function enabled(entry: Entry, kind: Section, world: string) {
  return (
    hasSection(entry.files, kind) &&
    (kind === section(entry.files) ? entry.worlds : (entry.textures ?? [])).includes(world)
  )
}
export function setEnabled(entry: Entry, kind: Section, world: string, value: boolean) {
  if (!hasSection(entry.files, kind)) return
  const key = kind === section(entry.files) ? 'worlds' : 'textures'
  const list = (entry[key] ?? []).filter((id) => id !== world)
  if (value) list.push(world)
  if (!value && kind === 'textures' && entry.resourceOrder) delete entry.resourceOrder[world]
  entry[key] = list
}
export function fromDocuments(documents: Documents): Files {
  if (new Blob(Object.values(documents)).size > limit) throw new Error('cv:uiInvalid')
  const m = readManifest(documents)
  const mod = m.type.includes('mod')
  if (
    m.resources?.some((k) => k !== 'theme' && k !== 'shader') ||
    m.engine ||
    m.dependencies ||
    m.conflicts
  )
    throw new Error('cv:uiInvalid')
  const header = {
    format: 1,
    id: m.id,
    name: defaultName(m),
    type: mod ? 'mod' : 'resource',
    version: m.version.join('.'),
    ...(m.license ? { license: m.license } : {}),
  }
  const contents: Documents = {}
  const allowed = new Set(['manifest.cv.json', m.icon, m.config, ...descriptionPaths(m), 'LICENSE'])
  for (const [path, text] of Object.entries(documents)) {
    if (allowed.has(path)) continue
    if (path === 'resources/ui/theme.json' && m.resources?.includes('theme'))
      contents['ui/theme.json'] = text
    else if (path === 'resources/effects.json' && m.resources?.includes('shader')) {
      const graph = JSON.parse(text),
        pass = graph?.passes?.[0]
      if (
        text.length > 4096 ||
        !Array.isArray(graph?.passes) ||
        graph.passes.length !== 1 ||
        Object.keys(graph).length !== 1 ||
        pass?.op !== 'bloom' ||
        pass.input !== 'color' ||
        pass.output !== 'glow' ||
        Object.keys(pass).length !== 3
      )
        throw new Error('cv:uiInvalid')
    } else if (mod && supportsFile('mods', path)) contents[path] = text
    else throw new Error('cv:uiInvalid')
  }
  if (
    (m.resources?.includes('theme') && !contents['ui/theme.json']) ||
    (m.resources?.includes('shader') && !documents['resources/effects.json'])
  )
    throw new Error('cv:uiInvalid')
  const files: Files = {
    source: documents,
    'manifest.json': header,
    ...Object.fromEntries(Object.entries(contents).map(([k, v]) => [k, parseDocument(v, limit)])),
  }
  validatePack(files, section(files))
  return files
}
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
    Object.keys(files).some(
      (k) =>
        k !== 'source' &&
        k !== 'manifest.json' &&
        !supportsFile(expected, k) &&
        !(files.source && k === 'ui/theme.json'),
    ) ||
    size(files) > limit
  )
    throw new Error('cv:uiInvalid')
  if (expected === 'mods') {
    const doc = files['ui/panels.json'] as {
      id?: string
      panels: {
        id: string
        title: string
        target: string
        children: { type: string; bind?: string; label?: string }[]
      }[]
    }
    if (
      !validPanels(doc) ||
      (doc.id !== undefined && doc.id.split(':')[0] !== m.id) ||
      new Blob([JSON.stringify(doc)]).size > 32768 ||
      doc.panels.some((panel) => panel.id.split(':')[0] !== m.id) ||
      new Set(doc.panels.map((panel) => panel.id)).size !== doc.panels.length
    )
      throw new Error('cv:uiInvalid')
    for (const { target } of fields(files)) {
      if (target === 'hud.visible' && !doc.panels.some((p) => p.target === 'hud'))
        throw new Error('cv:uiInvalid')
      if (
        target === 'backpack.columns' &&
        !doc.panels.some(
          (p) =>
            p.target === 'inventory' &&
            p.children.some((node) => node.type === 'slots' && node.bind === 'backpack'),
        )
      )
        throw new Error('cv:uiInvalid')
    }
    const labels = packLabels(files)
    for (const panel of doc.panels) {
      if (
        !Object.hasOwn(labels, panel.title) ||
        panel.children.some(
          (node) => node.label !== undefined && !Object.hasOwn(labels, node.label),
        )
      )
        throw new Error('cv:uiInvalid')
    }
  }
  if (
    ((expected === 'textures' && !files.source?.['resources/effects.json']) ||
      files['ui/theme.json']) &&
    resolveThemes([layer(files)]).rejected.length
  )
    throw new Error('cv:uiInvalid')
}

export interface Entry {
  files: Files
  worlds: string[]
  textures?: string[]
  resourceOrder?: Record<string, number>
  settings?: Record<string, Record<string, number | boolean>>
}
// Rank zero is the winning resource. Worlds without explicit ranks retain
// installation priority, and mod panel registration always uses library order.
export function displayEntries(entries: Entry[], kind: Section, world?: string) {
  const matches = entries.filter((entry) => hasSection(entry.files, kind))
  if (kind !== 'textures') return matches
  matches.reverse()
  if (world === undefined) return matches
  const rank = (entry: Entry) => entry.resourceOrder?.[world] ?? Number.MAX_SAFE_INTEGER
  return matches.sort((a, b) => rank(a) - rank(b))
}
export function activeResources(entries: Entry[], world: string) {
  return displayEntries(entries, 'textures', world).filter((entry) =>
    enabled(entry, 'textures', world),
  )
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
  const keys = new Set<string>()
  for (const entry of entries) {
    const { files, worlds } = entry
    if (files.source) entry.files = fromDocuments(files.source)
    else validatePack(files, section(files))
    const key = packKey(entry.files)
    if (keys.has(key)) throw new Error('cv:uiInvalid')
    keys.add(key)
    if (
      entry.textures &&
      (!Array.isArray(entry.textures) || entry.textures.some((id) => typeof id !== 'string'))
    )
      throw new Error('cv:uiInvalid')
    if (entry.settings !== undefined) {
      if (!entry.settings || Array.isArray(entry.settings) || typeof entry.settings !== 'object')
        throw new Error('cv:uiInvalid')
      for (const [world, data] of Object.entries(entry.settings)) {
        if (!data || Array.isArray(data) || typeof data !== 'object')
          throw new Error('cv:uiInvalid')
        values(entry, world)
      }
    }
    if (!Array.isArray(worlds) || !worlds.every((id) => typeof id === 'string'))
      throw new Error('cv:uiInvalid')
    const order = entry.resourceOrder
    if (
      order !== undefined &&
      (!order ||
        typeof order !== 'object' ||
        Array.isArray(order) ||
        Object.entries(order).some(
          ([world, rank]) =>
            !Number.isSafeInteger(rank) || rank < 0 || !enabled(entry, 'textures', world),
        ))
    )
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
    for (const entry of entries) {
      entry.worlds = entry.worlds.filter((world) => world !== id)
      if (entry.textures) entry.textures = entry.textures.filter((w) => w !== id)
      if (entry.resourceOrder) delete entry.resourceOrder[id]
      if (entry.settings) delete entry.settings[id]
    }
  })
}
function configured(entry: Entry, world: string): Files {
  const options = fields(entry.files)
  if (!options.length) return entry.files
  const selected = values(entry, world)
  const doc = JSON.parse(JSON.stringify(entry.files['ui/panels.json'])) as {
    panels: { target: string; children: { type: string; bind?: string; columns?: number }[] }[]
  }
  for (const option of options) {
    if (option.target === 'hud.visible' && !selected[option.key])
      doc.panels = doc.panels.filter((p) => p.target !== 'hud')
    if (option.target === 'backpack.columns')
      for (const panel of doc.panels)
        for (const item of panel.children) {
          if (item.type === 'slots' && item.bind === 'backpack')
            item.columns = Number(selected[option.key])
        }
  }
  return { ...entry.files, 'ui/panels.json': doc }
}
export function activeContent(id: string, entries: Entry[]) {
  const active = entries.filter(
    (entry) => enabled(entry, 'mods', id) || enabled(entry, 'textures', id),
  )
  if (new Set(active.map((e) => manifest(e.files).id)).size !== active.length)
    throw new Error('cv:uiConflict')
  const resources = activeResources(active, id)
  const shaders = resources.filter((e) => e.files.source?.['resources/effects.json'])
  if (shaders.length > 1) throw new Error('cv:uiConflict')
  const shader = shaders[0]
  const field = shader && fields(shader.files).find((f) => f.target === 'bloom.intensity')
  const bloom = shader ? (field ? Number(values(shader, id)[field.key]) / 100 : 0.5) : 0
  return {
    bloom,
    mods: active
      .filter((e) => enabled(e, 'mods', id))
      .map((e) => configured(e, id))
      .filter((files) => panelCount(files) > 0),
    // The renderer overlays from the bottom of the displayed stack to the top.
    themes: resources
      .filter((e) => e.files['ui/theme.json'])
      .reverse()
      .map((e) => layer(e.files)),
  }
}
export const panelCount = (files: Files) =>
  (files['ui/panels.json'] as { panels: unknown[] }).panels.length
export function displayName(files: Files) {
  const details = info(files)
  // Explicit manifest locales own the public name. Earlier UI packs used
  // their panel title as a localized catalog name.
  if (details?.default_locale) return details.name
  const en =
    i18n.global.locale.value === 'en-US' ? files['localization/en-US.json']?.title : undefined
  return en ?? files['localization/zh-CN.json']?.title ?? manifest(files).name
}

export function replacesBackpack(files: Files) {
  return (files['ui/panels.json'] as { panels: { replace?: string }[] } | undefined)?.panels.some(
    (panel) => panel.replace !== undefined,
  )
}
