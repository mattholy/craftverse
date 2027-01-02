// The multiplayer library contains only files installed by the player. A
// server supplies requirements, never bytes, credentials or settings.
import { normalize } from '../../../../shared/cvpack/manifest'
import validateManifest from 'virtual:cv-manifest-schema'
import {
  github,
  pinnedSource,
  local,
  maxBytes,
  maxFiles,
  validSource,
  type Files,
} from '../../../../shared/cvpack/source'
import { catalog } from '../catalog'
import { contentName } from '../contentId'
import type { Profile } from '../games'

export { validSource }
export type Requirement = {
  kind: 'mod' | 'resource' | 'shader'
  id: string
  version: string
  digest: string
  github?: string
}
export type Data = Profile['packages'][number] & { game?: string; files: Files }
export type Installed =
  | { kind: 'mod'; pack: Data }
  | { kind: 'resource'; colors: Record<string, number[]> }
  | { kind: 'shader'; effects: string }

const invalid = () => new Error('cv:serverPacks')
const storage = () => new Error('cv:packStorage')
const encoder = new TextEncoder()
const library = 'multiplayer-packs'
const budget = 64 * 1024 * 1024
const optional = {
  game: 'game.json',
  creative: 'ui/creative.json',
  ui: 'ui/panels.json',
  actions: 'ui/actions.json',
  sounds: 'ui/sounds.json',
  theme: 'ui/theme.json',
  zh: 'localization/zh-CN.json',
  en: 'localization/en-US.json',
}

function object(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value)
}

async function checkDigest(value: object, expected: string) {
  const bytes = encoder.encode(JSON.stringify(value))
  if (bytes.length > 2 * maxBytes) throw invalid()
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
  if (Array.from(hash, (b) => b.toString(16).padStart(2, '0')).join('') !== expected)
    throw invalid()
}

// Field order must match library.ts and panel/backend/packs.rs. Only sort
// file paths. Re-serializing the JSON inside a file would change its digest.
export async function verifyPackage(pack: Data, digest: string): Promise<Data> {
  if (
    !pack ||
    pack.digest !== digest ||
    !object(pack.files) ||
    !Object.entries(pack).every(
      ([key, value]) =>
        key === 'files' ||
        (typeof value === 'string' &&
          (key === 'manifest' || key === 'digest' || Object.hasOwn(optional, key))),
    )
  )
    throw invalid()
  const manifest = JSON.parse(pack.manifest)
  if (!validateManifest(manifest) || manifest.type !== 'mod' || Object.hasOwn(manifest, 'script'))
    throw invalid()
  const paths = Object.keys(pack.files).sort()
  if (
    !paths.length ||
    paths.length > maxFiles ||
    paths.some(
      (path) =>
        !/^data\/(?:blocks\/[a-z][a-z0-9_]*|workshop|worldgen)\.json$/.test(path) ||
        typeof pack.files[path] !== 'string',
    )
  )
    throw invalid()
  const files = Object.fromEntries(paths.map((path) => [path, pack.files[path]]))
  const { game, creative, ui, actions, sounds, theme, zh, en } = pack
  await checkDigest(
    { manifest: pack.manifest, game, files, creative, ui, actions, sounds, theme, zh, en },
    digest,
  )
  return pack
}

function mod(files: Files, digest: string): Data {
  const { 'manifest.json': manifest, ...data } = files
  if (!manifest) throw invalid()
  for (const [alias, path] of [
    ['world.json', 'data/worldgen.json'],
    ['ui.json', 'ui/panels.json'],
  ] as const) {
    if (data[alias] === undefined) continue
    if (Object.hasOwn(data, path)) throw invalid()
    data[path] = data[alias]
    delete data[alias]
  }
  const pack: Data = { manifest, files: data, digest }
  for (const key of Object.keys(optional) as (keyof typeof optional)[]) {
    const path = optional[key]
    if (data[path] !== undefined) {
      pack[key] = data[path]
      delete data[path]
    }
  }
  if (!pack.game && (pack.ui || pack.theme || pack.creative)) throw invalid()
  return pack
}

// Match the engine's restricted graph in packs/effect.rs. No shader code.
function validateEffect(effects: string) {
  if (encoder.encode(effects).length > 4096) throw invalid()
  const graph = JSON.parse(effects)
  const pass = graph.passes?.[0]
  if (
    Object.keys(graph).length !== 1 ||
    !Array.isArray(graph.passes) ||
    graph.passes.length !== 1 ||
    !pass ||
    Object.keys(pass).length !== 3 ||
    pass.op !== 'bloom' ||
    pass.input !== 'color' ||
    pass.output !== 'glow'
  )
    throw invalid()
}

async function verify(req: Requirement, files: Files): Promise<Installed> {
  if (!object(files) || Object.keys(files).length > maxFiles) throw invalid()
  let remaining = maxBytes
  for (const [path, text] of Object.entries(files)) {
    if (path.length > 256 || typeof text !== 'string') throw invalid()
    remaining -= encoder.encode(text).length
    if (remaining < 0 || !object(JSON.parse(text))) throw invalid()
  }
  const manifest = files['manifest.json']
  if (!manifest) throw invalid()
  const info = JSON.parse(manifest)
  if (info.version !== req.version || info.type !== req.kind || info.id?.length > 64)
    throw invalid()
  if (req.kind === 'resource') {
    if (Object.keys(files).length !== 2 || !files['resource.json'] || !validateManifest(info))
      throw invalid()
    const resource = JSON.parse(files['resource.json'])
    const { id, version } = resource
    if (
      Object.keys(resource).length !== 3 ||
      id !== req.id ||
      !contentName(id, 'resource', info.id) ||
      version !== req.version ||
      typeof version !== 'string' ||
      !version.trim() ||
      version.length > 64 ||
      /\p{Cc}/u.test(version) ||
      !object(resource.colors)
    )
      throw invalid()
    const keys = Object.keys(resource.colors).sort()
    if (!keys.length || keys.length > 4096) throw invalid()
    const colors: Record<string, number[]> = {}
    for (const key of keys) {
      const rgb = resource.colors[key]
      if (
        !contentName(key, 'block') ||
        !Array.isArray(rgb) ||
        rgb.length !== 3 ||
        !rgb.every((v) => Number.isInteger(v) && v >= 0 && v <= 255)
      )
        throw invalid()
      colors[key] = rgb
    }
    await checkDigest({ id, version, colors }, req.digest)
    return { kind: 'resource', colors }
  }
  if (info.id !== req.id) throw invalid()
  if (req.kind === 'mod')
    return { kind: 'mod', pack: await verifyPackage(mod(files, req.digest), req.digest) }
  const effects = files['effects.json']
  if (
    req.kind !== 'shader' ||
    !effects ||
    Object.keys(files).length !== 2 ||
    !validateManifest(info)
  )
    throw invalid()
  validateEffect(effects)
  await checkDigest({ manifest, effects }, req.digest)
  return { kind: 'shader', effects }
}

async function hasLibrary(): Promise<boolean | undefined> {
  // Older browsers cannot enumerate catalogs. Still allow direct lookups for
  // required packages there, but skip the optional pre-join scan.
  return (await indexedDB.databases?.())?.some((db) => db.name === 'craftverse-' + library)
}

// The join form can offer preferences without connecting to a server. Read
// only an existing catalog, verify each shader and combine revisions by ID.
export async function installedShaders(): Promise<string[]> {
  if (!(await hasLibrary())) return []
  const rows: [string, Blob][] = []
  await catalog(library, 'readonly', (store) => {
    const cursor = store.openCursor()
    cursor.onsuccess = () => {
      const row = cursor.result
      if (!row) return
      if (
        typeof row.key === 'string' &&
        row.value instanceof Blob &&
        row.value.size <= 2 * maxBytes
      )
        rows.push([row.key, row.value])
      row.continue()
    }
    return cursor
  })
  const ids = new Set<string>()
  for (const [digest, blob] of rows) {
    try {
      const files = JSON.parse(await blob.text())
      if (!files['effects.json']) continue
      const { id, version } = JSON.parse(files['manifest.json'])
      if (ids.has(id)) continue
      await verify({ kind: 'shader', id, version, digest }, files)
      ids.add(id)
    } catch {
      // One corrupt record must not obscure other installed shaders.
    }
  }
  return [...ids].sort()
}

export async function loadInstalled(req: Requirement): Promise<Installed | undefined> {
  let blob: unknown
  try {
    // Looking up a missing requirement must not create a new database.
    if ((await hasLibrary()) === false) return
    blob = await catalog(library, 'readonly', (store) => store.get(req.digest))
  } catch {
    throw storage()
  }
  if (!(blob instanceof Blob) || blob.size > 2 * maxBytes) return
  try {
    return await verify(req, JSON.parse(await blob.text()))
  } catch {
    // An invalid record can be replaced by explicitly reinstalling this digest.
    return
  }
}

async function save(req: Requirement, files: Files, signal?: AbortSignal) {
  try {
    files = normalize(files)
  } catch {
    throw invalid()
  }
  const blob = new Blob([JSON.stringify(files)])
  if (blob.size > 2 * maxBytes) throw invalid()
  await verify(req, files).catch(() => {
    throw invalid()
  })
  signal?.throwIfAborted()
  try {
    // Count and commit in one read/write transaction so two tabs cannot
    // exceed the library budget. Cursor values are blobs, not decoded JSON.
    await catalog(library, 'readwrite', (store) => {
      let size = blob.size
      const cursor = store.openCursor()
      cursor.onsuccess = () => {
        const row = cursor.result
        if (row && row.key !== req.digest && row.value instanceof Blob) size += row.value.size
        if (size > budget || signal?.aborted) store.transaction.abort()
        else if (row) row.continue()
        else store.put(blob, req.digest)
      }
      return cursor
    })
  } catch {
    signal?.throwIfAborted()
    throw storage()
  }
}

export async function installLocal(req: Requirement, files: File[]): Promise<void> {
  const data = await local(files).catch(() => {
    throw invalid()
  })
  await save(req, data)
}

export async function installGithub(req: Requirement, signal: AbortSignal): Promise<void> {
  signal.throwIfAborted()
  if (!req.github) throw invalid()
  let url: string
  try {
    url = pinnedSource(req.github, req.version)
  } catch {
    throw invalid()
  }
  const timeout = AbortSignal.any([signal, AbortSignal.timeout(90000)])
  const data = await github(url, timeout).catch((error: unknown) => {
    signal.throwIfAborted()
    if (
      error instanceof SyntaxError ||
      (error instanceof Error && ['packageInvalid', 'packageSize'].includes(error.message))
    )
      throw invalid()
    throw new Error('cv:packDownload')
  })
  await save(req, data, signal)
}
