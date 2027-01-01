import { isPackageId } from './contentId'

// This is the serialized packs::Lock. Never serialize host library entries,
// access grants, credentials or file handles along with package pins.
export interface Dependency {
  namespace: string
  version: string
  digest: string
  source?: string
}
export function portableLabel(s: unknown): s is string {
  return typeof s === 'string' && /^[a-zA-Z0-9_.:+-]{1,256}$/.test(s)
}
export function pinned(raw: string | undefined): Dependency[] {
  if (raw === undefined) return []
  if (typeof raw !== 'string') throw new Error('cv:archive')
  const lock = JSON.parse(raw)
  if (
    lock.format !== 1 ||
    !portableLabel(lock.engine) ||
    !Array.isArray(lock.packages) ||
    Object.keys(lock).length !== 3
  )
    throw new Error('cv:archive')
  const seen = new Set<string>()
  return lock.packages.map((entry: Record<string, unknown>) => {
    const { id, source, version, digest, gameplay } = entry
    if (
      Object.keys(entry).length !== 5 ||
      !portableLabel(id) ||
      !isPackageId(id) ||
      !portableLabel(version) ||
      !portableLabel(source) ||
      !portableLabel(digest) ||
      typeof gameplay !== 'boolean' ||
      seen.has(id)
    )
      throw new Error('cv:archive')
    seen.add(id)
    return { namespace: id, version, digest, source }
  })
}
