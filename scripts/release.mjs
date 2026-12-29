import { kind } from './version.mjs'
import { digest } from './pages.mjs'

export const roles = ['server', 'client', 'sdk', 'linux', 'windows', 'macos']

// Only the isolated rehearsal can write here. No GitHub or registry credentials.
export function prepare(request, history) {
  const { version, sha } = request
  if (
    request.trigger !== 'manual' ||
    kind(version) !== 'release' ||
    !/^[a-f0-9]{40}$/.test(sha) ||
    request.checkedSha !== sha ||
    request.checks !== 'success' ||
    request.dirty !== false
  )
    throw new Error('Invalid release request')
  const prior = history.get(version)
  if (prior) {
    if (prior.sha !== sha || prior.status === 'published') throw new Error('Locked release')
    return prior
  }
  const draft = { id: 'sample-' + version, version, sha, status: 'draft', objects: {} }
  history.set(version, draft)
  return draft
}

export function verify(draft, manifest, read, mode) {
  if (
    mode !== 'rehearsal' ||
    manifest.sample !== true ||
    manifest.version !== draft.version ||
    manifest.sha !== draft.sha ||
    manifest.site?.version !== draft.version ||
    manifest.site?.sha !== draft.sha ||
    new Set(manifest.items.map((item) => item.file)).size !== roles.length ||
    manifest.items.length !== roles.length
  )
    throw new Error('Invalid sample manifest')
  for (const role of roles) {
    const item = manifest.items.find((entry) => entry.role === role)
    if (
      !item ||
      item.version !== draft.version ||
      item.sha !== draft.sha ||
      item.size <= 0 ||
      !/^[a-f0-9]{64}$/.test(item.checksum)
    )
      throw new Error('Invalid product ' + role)
    const actual = read(item.file)
    if (
      !actual ||
      actual.role !== role ||
      actual.size !== item.size ||
      actual.checksum !== item.checksum ||
      (['client', 'server'].includes(role) &&
        (!/^sha256:[a-f0-9]{64}$/.test(item.digest) || actual.digest !== item.digest))
    )
      throw new Error('Unavailable or corrupt ' + role)
  }
}

export function publish(draft, manifest, read, upload, mode) {
  if (draft.status !== 'draft') throw new Error('Locked release')
  verify(draft, manifest, read, mode)
  const hash = digest(JSON.stringify(manifest, null, 2) + '\n')
  if (draft.hash && draft.hash !== hash) throw new Error('Changed draft')
  draft.hash = hash
  for (const role of roles) {
    const item = manifest.items.find((entry) => entry.role === role)
    if (draft.objects[role] === item.checksum) continue
    if (upload(item) !== item.checksum) throw new Error('Upload failed ' + role)
    draft.objects[role] = item.checksum
  }
  draft.status = 'published'
  return Object.freeze({
    name: 'release',
    action: 'published',
    draft: false,
    prerelease: false,
    verified: true,
    id: draft.id,
    tag: draft.version,
    sha: draft.sha,
    hash,
  })
}
