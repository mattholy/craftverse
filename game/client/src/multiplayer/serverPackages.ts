// Only JSON package data reaches the session-local network catalog. Never
// install these bytes, mount package UI, or grant any code execution rights.
import { isPackageId } from '../contentId'
import type { Profile } from '../games'

type Data = Profile['packages'][number] & { game?: string; files: Record<string, string> }
const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
const limit = 16 * 1024 * 1024
const invalid = () => new Error('cv:serverPacks')
const fields = [
  'manifest',
  'game',
  'files',
  'creative',
  'ui',
  'actions',
  'sounds',
  'theme',
  'zh',
  'en',
  'digest',
]

export async function verifyPackage(pack: Data, digest: string) {
  if (
    !pack ||
    pack.digest !== digest ||
    !pack.files ||
    Array.isArray(pack.files) ||
    typeof pack.files !== 'object' ||
    !Object.entries(pack).every(
      ([key, value]) => fields.includes(key) && (key === 'files' || typeof value === 'string'),
    )
  )
    throw invalid()
  const manifest = JSON.parse(pack.manifest)
  if (manifest?.type !== 'mod' || manifest.format !== 1 || Object.hasOwn(manifest, 'script'))
    throw invalid()
  // Same field and path ordering as library.ts, independent of JSON map order.
  const files = Object.fromEntries(
    Object.keys(pack.files)
      .sort()
      .map((path) => {
        if (
          !/^data\/(?:blocks\/[a-z][a-z0-9_]*|workshop|worldgen)\.json$/.test(path) ||
          typeof pack.files[path] !== 'string'
        )
          throw invalid()
        return [path, pack.files[path]!]
      }),
  )
  const { game, creative, ui, actions, sounds, theme, zh, en } = pack
  const bytes = encoder.encode(
    JSON.stringify({
      manifest: pack.manifest,
      game,
      files,
      creative,
      ui,
      actions,
      sounds,
      theme,
      zh,
      en,
    }),
  )
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
  if (Array.from(hash, (b) => b.toString(16).padStart(2, '0')).join('') !== digest) throw invalid()
  return pack
}

type Reader = (length: number) => Promise<Uint8Array>
export async function serverCatalog(
  read: Reader,
  request: (indices: Uint8Array<ArrayBuffer>) => Promise<void>,
  signal: AbortSignal,
) {
  let remaining = limit
  async function frame(max: number, plan = false) {
    const size = new DataView((await read(4)).buffer).getUint32(0)
    if (plan && !size) return undefined
    if (!size || size > max) throw invalid()
    if (!plan) remaining -= size
    const bytes = new Uint8Array(size)
    for (let i = 0; i < size; i += 16384) bytes.set(await read(Math.min(size - i, 16384)), i)
    return JSON.parse(decoder.decode(bytes))
  }
  try {
    const plan = await frame(65536, true)
    if (plan === undefined) return undefined
    const { root, roots, digests, available } = plan
    if (
      !isPackageId(root) ||
      !roots ||
      !Object.hasOwn(roots, root) ||
      !Object.entries(roots).every(
        ([id, version]) => isPackageId(id) && typeof version === 'string',
      ) ||
      !Array.isArray(digests) ||
      !digests.length ||
      digests.length > 128 ||
      !Array.isArray(available) ||
      available.length !== digests.length ||
      new Set(digests).size !== digests.length
    )
      throw invalid()
    const { loaders } = await import('virtual:cv-games')
    const missing: number[] = []
    for (const [i, digest] of digests.entries()) {
      if (typeof digest !== 'string' || !/^[0-9a-f]{64}$/.test(digest)) throw invalid()
      if (!Object.hasOwn(loaders, digest)) {
        if (available[i] !== true) throw invalid()
        missing.push(i)
      }
    }
    await request(Uint8Array.of(missing.length, ...missing))
    const packages = []
    for (const digest of digests) {
      signal.throwIfAborted()
      const load = loaders[digest]
      const pack = load ? await load() : await verifyPackage(await frame(remaining), digest)
      if (load) remaining -= encoder.encode(JSON.stringify(pack)).length
      if (remaining < 0 || pack.digest !== digest) throw invalid()
      packages.push(pack)
    }
    const gpu = await import('../generated/gpu.js')
    const catalog = gpu.Play.network_catalog(JSON.stringify({ root, roots, packages }))
    if (catalog?.length !== 66) throw invalid()
    return new Uint8Array(catalog)
  } catch {
    signal.throwIfAborted()
    throw invalid()
  }
}
