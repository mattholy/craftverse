import validate from 'virtual:cv-manifest.cv-schema'
import type { Files } from './source'
import { png } from './archive'

export interface Manifest {
  format: 1
  id: string
  name?: string
  version: [number, number, number]
  icon: string
  short_desc: string
  long_desc?: string
  author?: string
  type: ('mod' | 'resource')[]
  resources?: string[]
  permission?: string[]
  config?: 'ui/config.json'
  repo?: unknown
  license?: string
  engine?: string
  dependencies?: Record<string, string>
  conflicts?: Record<string, string>
  script?: unknown
}
export interface Field {
  key: string
  label: { 'zh-CN': string; 'en-US': string }
  type: 'integer' | 'boolean'
  min?: number
  max?: number
  default: number | boolean
  target: 'backpack.columns' | 'hud.visible' | 'bloom.intensity'
}
export interface Metadata {
  id: string
  name: string
  version: string
  author?: string
  icon: string
  short_desc: string
  description?: string
  permissions: string[]
  repo?: string
}
const invalid = () => new Error('packageInvalid')

export function updateUrl(repo: unknown) {
  if (typeof repo !== 'string' || repo.length > 2048) return
  const match = /^https:\/\/github\.com\/([\w-]+)\/([\w.-]+)\/?$/.exec(repo)
  if (!match) return
  const name = match[2]!.replace(/\.git$/, '')
  if (!name || /^\.+$/.test(name)) return
  return 'https://github.com/' + match[1] + '/' + name + '/releases/latest'
}
export function compareVersions(a: string, b: string) {
  const other = b.split('.').map(Number)
  for (const [i, part] of a.split('.').entries()) {
    const delta = Number(part) - other[i]!
    if (delta) return delta
  }
  return 0
}

// JSON.parse accepts duplicate keys. Reject ambiguous manifest and config
// objects, including escaped spellings of the same member name.
function document(text: string) {
  if (!text || text.length > 65536) throw invalid()
  const result = JSON.parse(text)
  const stack: Set<string>[] = []
  for (const [token] of text.matchAll(/"(?:[^"\\]|\\.)*"\s*:?|[{}]/g)) {
    if (token === '{') stack.push(new Set())
    else if (token === '}') stack.pop()
    else if (token.endsWith(':')) {
      const key = JSON.parse(token.slice(0, -1))
      const keys = stack.at(-1)!
      if (keys.has(key)) throw invalid()
      keys.add(key)
    }
  }
  return result
}

export function configFields(text?: string): Field[] {
  if (text === undefined) return []
  const doc = document(text)
  if (
    doc?.format !== 1 ||
    Object.keys(doc).length !== 2 ||
    !Array.isArray(doc.fields) ||
    !doc.fields.length ||
    doc.fields.length > 16
  )
    throw invalid()
  const keys = new Set<string>(),
    targets = new Set<string>()
  for (const f of doc.fields) {
    if (
      typeof f?.key !== 'string' ||
      !/^[a-z][a-z0-9_]{0,47}$/.test(f.key) ||
      keys.has(f.key) ||
      targets.has(f.target) ||
      !f.label ||
      Object.keys(f.label).length !== 2 ||
      ['zh-CN', 'en-US'].some(
        (k) => typeof f.label[k] !== 'string' || !f.label[k].trim() || f.label[k].length > 96,
      )
    )
      throw invalid()
    keys.add(f.key)
    targets.add(f.target)
    if (f.target === 'hud.visible') {
      if (f.type !== 'boolean' || typeof f.default !== 'boolean' || Object.keys(f).length !== 5)
        throw invalid()
    } else {
      if (
        !['backpack.columns', 'bloom.intensity'].includes(f.target) ||
        f.type !== 'integer' ||
        Object.keys(f).length !== 7 ||
        ![f.min, f.max, f.default].every(Number.isInteger) ||
        f.min > f.default ||
        f.default > f.max ||
        (f.target === 'backpack.columns' ? f.min < 1 || f.max > 9 : f.min < 0 || f.max > 100)
      )
        throw invalid()
    }
  }
  return doc.fields
}

export function readManifest(files: Files): Manifest {
  const m: Manifest = document(files['manifest.cv.json']!)
  if (
    !validate(m) ||
    files['manifest.json'] !== undefined ||
    m.script ||
    !files[m.icon] ||
    !png(files[m.icon]!) ||
    (m.long_desc &&
      (!files[m.long_desc]?.trim() || new Blob([files[m.long_desc]!]).size > 128 * 1024)) ||
    (m.config && !files[m.config]) ||
    (!m.config && Object.hasOwn(files, 'ui/config.json'))
  )
    throw invalid()
  for (const path of Object.keys(files)) {
    if (
      (path.endsWith('.png') && path !== m.icon) ||
      (path.endsWith('.md') && path !== m.long_desc)
    )
      throw invalid()
  }
  for (const field of configFields(files['ui/config.json'])) {
    if (
      field.target === 'bloom.intensity'
        ? !m.resources?.includes('shader')
        : !m.type.includes('mod') || !files['ui/panels.json']
    )
      throw invalid()
  }
  return m
}
export function metadata(files: Files): Metadata | undefined {
  if (!Object.hasOwn(files, 'manifest.cv.json')) return
  const m = readManifest(files)
  return {
    id: m.id,
    name: m.name ?? m.id,
    version: m.version.join('.'),
    author: m.author,
    short_desc: m.short_desc,
    permissions: (m.permission ?? []).map((name) => m.id + ':permission:' + name),
    description: m.long_desc ? files[m.long_desc] : undefined,
    icon: 'data:image/png;base64,' + files[m.icon],
    repo: updateUrl(m.repo)?.slice(0, -'/releases/latest'.length),
  }
}

// The engine and network hash the internal documents. Keep display-only
// assets out of those documents and preserve all original bytes for export.
export function normalize(files: Files): Files {
  const m = readManifest(files)
  if (m.type.length !== 1 || (m.resources && m.resources.length !== 1)) throw invalid()
  const { id, license, engine, dependencies, conflicts } = m
  const type = m.resources?.includes('shader') ? 'shader' : m.type[0]
  const result: Files = {
    'manifest.json': JSON.stringify({
      format: 1,
      id,
      name: m.name ?? id,
      version: m.version.join('.'),
      type,
      license,
      engine,
      dependencies,
      conflicts,
      permission: m.permission,
      graph: type === 'shader' ? 'effects.json' : undefined,
    }),
  }
  for (const [path, text] of Object.entries(files)) {
    if (['manifest.cv.json', m.icon, m.long_desc, m.config, 'LICENSE'].includes(path)) continue
    if (type === 'mod') {
      if (path.startsWith('resources/') || path === 'effects.json' || path === 'resource.json')
        throw invalid()
      result[path] = text
    } else {
      const name =
        type === 'shader'
          ? 'effects.json'
          : m.resources?.includes('theme')
            ? 'ui/theme.json'
            : 'resource.json'
      if (
        path !== 'resources/' + name ||
        (name === 'resource.json' && !m.resources?.includes('textures'))
      )
        throw invalid()
      result[name] = text
    }
  }
  if (Object.keys(result).length < 2) throw invalid()
  return result
}
