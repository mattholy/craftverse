// A plan describes the current world, never a source of package files. Resolve
// only the selected identities and leave unrelated installed packages dormant.
import { contentName, isPackageId } from '../contentId'
import type { Profile } from '../games'
import { loadInstalled, validSource, type Requirement } from './installedPacks'

const encoder = new TextEncoder()
const decoder = new TextDecoder('utf-8', { fatal: true })
const limit = 16 * 1024 * 1024
const invalid = () => new Error('cv:serverPacks')
type Reader = (length: number) => Promise<Uint8Array>
type Plan = Omit<Profile, 'packages'> & { packages: Requirement[] }

function validRequirement(req: Requirement): boolean {
  if (!req || typeof req !== 'object') return false
  const { kind, id, version, digest, github } = req
  return (
    Object.keys(req).every((k) => ['id', 'kind', 'version', 'digest', 'github'].includes(k)) &&
    (kind === 'resource'
      ? !!contentName(id, 'resource')
      : (kind === 'mod' || kind === 'shader') && isPackageId(id)) &&
    typeof version === 'string' &&
    !!version.trim() &&
    [...version].length <= 64 &&
    !/\p{Cc}/u.test(version) &&
    typeof digest === 'string' &&
    /^[0-9a-f]{64}$/.test(digest) &&
    (github === undefined || validSource(github))
  )
}

async function readPlan(read: Reader): Promise<Plan> {
  const size = new DataView((await read(4)).buffer).getUint32(0)
  if (!size || size > 512 * 1024) throw invalid()
  const bytes = new Uint8Array(size)
  for (let i = 0; i < size; i += 16384) bytes.set(await read(Math.min(size - i, 16384)), i)
  const { root, roots, packages }: Plan = JSON.parse(decoder.decode(bytes))
  if (
    !isPackageId(root) ||
    !roots ||
    typeof roots !== 'object' ||
    Array.isArray(roots) ||
    !Object.hasOwn(roots, root) ||
    !Object.entries(roots).every(
      ([id, version]) => isPackageId(id) && typeof version === 'string',
    ) ||
    !Array.isArray(packages) ||
    !packages.length ||
    packages.length > 225 ||
    !packages.every(validRequirement) ||
    new Set(packages.map((p) => p.kind + '/' + p.id)).size !== packages.length ||
    new Set(packages.map((p) => p.digest)).size !== packages.length
  )
    throw invalid()
  const mods = packages.filter((p) => p.kind === 'mod')
  if (
    mods.length > 128 ||
    !Object.keys(roots).every((id) => mods.some((p) => p.id === id)) ||
    packages.filter((p) => p.kind === 'resource').length > 96 ||
    packages.filter((p) => p.kind === 'shader').length > 1
  )
    throw invalid()
  return { root, roots, packages }
}

export async function serverCatalog(read: Reader, signal: AbortSignal) {
  try {
    const plan = await readPlan(read)
    const { loaders } = await import('virtual:cv-games')
    const missing: Requirement[] = []
    const packages: Profile['packages'] = []
    let remaining = limit
    for (const req of plan.packages) {
      signal.throwIfAborted()
      const bundled = req.kind === 'mod' && Object.hasOwn(loaders, req.digest)
      const installed = bundled
        ? { kind: 'mod' as const, pack: await loaders[req.digest]!() }
        : await loadInstalled(req)
      if (!installed) {
        missing.push(req)
        continue
      }
      if (installed.kind !== req.kind) throw invalid()
      if (installed.kind === 'mod') {
        const { pack } = installed
        const manifest = JSON.parse(pack.manifest)
        if (
          pack.digest !== req.digest ||
          manifest.id !== req.id ||
          manifest.version !== req.version
        )
          throw invalid()
        remaining -= encoder.encode(JSON.stringify(pack)).length
        if (remaining < 0) throw invalid()
        packages.push(pack)
      }
    }
    signal.throwIfAborted()
    if (missing.length) return { missing }
    const gpu = await import('../generated/gpu.js')
    const selection = { root: plan.root, roots: plan.roots, packages }
    const catalog = gpu.Play.network_catalog(JSON.stringify(selection))
    if (catalog?.length !== 66) throw invalid()
    // Only acknowledge after every pin was verified. Priority is significant.
    const pins = plan.packages.map((p) => p.digest).join('')
    const receipt = new Uint8Array(await crypto.subtle.digest('SHA-256', encoder.encode(pins)))
    return { catalog: new Uint8Array(catalog), receipt, required: plan.packages, selection }
  } catch (error) {
    signal.throwIfAborted()
    if (error instanceof Error && error.message === 'cv:packStorage') throw error
    throw invalid()
  }
}
