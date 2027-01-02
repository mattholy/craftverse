// Shared by the panel and multiplayer client. Only known SDK payloads are
// downloaded and neither site sends credentials. Each caller checks the data.
import { png, unpack } from './archive.ts'
export type Files = Record<string, string>
export const maxBytes = 8 * 1024 * 1024
export const maxFiles = 2048
const supported =
  /^(?:(?:game|ui|world)|data\/(?:blocks\/[a-z][a-z0-9_]*|workshop|worldgen)|ui\/(?:creative|panels|actions|sounds|theme))\.json$/

export const localeFile =
  /^localization\/([a-z]{2,3}(?:-[A-Z][a-z]{3})?(?:-(?:[A-Z]{2}|[0-9]{3}))?)\.json$/

const extension = '.cvpack'
const invalid = () => new Error('packageInvalid')
function check(bytes: number) {
  if (bytes > maxBytes) throw new Error('packageSize')
}

async function archive(bytes: Uint8Array): Promise<Files> {
  const files = await unpack(bytes).catch((error: unknown) => {
    if (error instanceof Error && error.message === 'packageSize') throw error
    throw invalid()
  })

  if (
    Object.keys(files).some(
      (path) =>
        !supported.test(path) &&
        !localeFile.test(path) &&
        !/^(?:manifest\.cv\.json|LICENSE|ui\/config\.json|resources\/(?:ui\/theme|effects|resource)\.json|assets\/.*\.png|.*\.md)$/.test(
          path,
        ),
    )
  )
    throw invalid()

  // The V1 payloads currently support exactly one PNG. Verify the bounded
  // header and checksums before asking the browser to decode the compressed pixels.
  const images = Object.keys(files).filter((path) => path.endsWith('.png'))
  if (images.length !== 1) throw invalid()
  const icon = files[images[0]!]!
  if (!png(icon)) throw invalid()
  if (typeof globalThis.createImageBitmap === 'function') {
    const data = Uint8Array.from(atob(icon), (byte) => byte.charCodeAt(0))
    const image = await globalThis
      .createImageBitmap(new Blob([data], { type: 'image/png' }))
      .catch(() => {
        throw invalid()
      })
    image.close()
  }
  return files
}

export async function local(files: File[]): Promise<Files> {
  const file = files[0]
  if (files.length !== 1 || !file?.name.endsWith(extension) || file.webkitRelativePath)
    throw invalid()
  check(file.size)
  return archive(new Uint8Array(await file.arrayBuffer()))
}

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

const versionPattern = /^(?:0|[1-9][0-9]{0,8})(?:\.(?:0|[1-9][0-9]{0,8})){2}$/
const failed = () => new Error('github')
export function githubSource(input: string) {
  if (typeof input !== 'string' || input.length > 2048) throw failed()
  const match =
    /^https:\/\/(github\.com|raw\.githubusercontent\.com)\/([\w-]+)\/([\w.-]+)((?:\/[\w.-]+)*)\/?$/.exec(
      input,
    )
  if (!match) throw failed()
  const base = match[2] + '/' + match[3]!.replace(/\.git$/, '')
  if (!updateUrl('https://github.com/' + base)) throw failed()
  const path = match[1] === 'github.com' ? match[4]! : '/blob' + match[4]
  if (['', '/tree/dist', '/releases', '/releases/latest'].includes(path)) return { base }
  const tag = /^\/releases\/tag\/v([\d.]+)$/.exec(path)?.[1]
  if (tag && versionPattern.test(tag)) return { base, version: tag }
  const file =
    /^\/(?:blob\/dist|releases\/download\/v([\d.]+)|releases\/latest\/download)\/([a-z0-9_-]{1,64}-([\d.]+)\.cvpack)$/.exec(
      path,
    )
  if (!file || !versionPattern.test(file[3]!) || (file[1] && file[1] !== file[3])) throw failed()
  return { base, version: file[3]!, name: file[2]! }
}

export function validSource(input: string) {
  try {
    githubSource(input)
    return true
  } catch {
    return false
  }
}

export function pinnedSource(input: string, version: string) {
  const target = githubSource(input)
  if (!versionPattern.test(version) || (target.version && target.version !== version))
    throw failed()
  return target.version ? input : 'https://github.com/' + target.base + '/releases/tag/v' + version
}

function reader(base: string, signal: AbortSignal, download: typeof fetch) {
  async function read(path: string, raw = false) {
    const reply = await download('https://api.github.com/repos/' + base + '/' + path, {
      credentials: 'omit',
      redirect: 'error',
      cache: 'no-store',
      headers: { Accept: raw ? 'application/vnd.github.raw+json' : 'application/vnd.github+json' },
      referrerPolicy: 'no-referrer',
      signal,
    })
    if (
      reply.status === 429 ||
      (reply.status === 403 &&
        (reply.headers.get('x-ratelimit-remaining') === '0' || reply.headers.has('retry-after')))
    )
      throw new Error('githubLimited')
    if (!reply.ok || !reply.body || reply.redirected)
      throw new Error(raw && reply.status === 404 ? 'githubDist' : 'github')
    const stream = reply.body.getReader()
    const parts: Uint8Array[] = []
    let size = 0
    try {
      check(Number(reply.headers.get('content-length')))
      for (;;) {
        const { done, value } = await stream.read()
        if (done) break
        size += value.byteLength
        check(size)
        parts.push(value)
      }
    } finally {
      await stream.cancel()
    }
    const bytes = new Uint8Array(size)
    let offset = 0
    for (const part of parts) {
      bytes.set(part, offset)
      offset += part.length
    }
    return bytes
  }
  async function json(path: string, raw = false) {
    const data = await read(path, raw)
    try {
      return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(data))
    } catch {
      throw new Error(raw ? 'githubDist' : 'github')
    }
  }
  return { read, json }
}

type Release = { tag_name: string; draft: boolean; prerelease: boolean }
function stable(info: Release) {
  if (info?.draft !== false || info.prerelease !== false || typeof info.tag_name !== 'string')
    return
  const version = info.tag_name.slice(1)
  if (info.tag_name.startsWith('v') && versionPattern.test(version)) return version
}

// GitHub's Latest marker, not release order or the contents of dist, selects the default.
export async function githubVersions(input: string, signal: AbortSignal, download = fetch) {
  const { base } = githubSource(input)
  const { json } = reader(base, signal, download)
  const latest = stable(await json('releases/latest'))
  const versions = new Set<string>()
  if (latest) versions.add(latest)
  for (let page = 1; page <= 10; page++) {
    const list = await json('releases?per_page=100&page=' + page)
    if (!Array.isArray(list)) throw failed()
    for (const item of list) {
      const version = stable(item)
      if (version) versions.add(version)
    }
    if (list.length < 100) break
  }
  if (!versions.size) throw failed()
  return [...versions]
}

export function verifyGithubManifest(files: Files, name: string, input: string) {
  const m = JSON.parse(files['manifest.cv.json'] ?? 'null')
  const target = githubSource(input)
  const version = Array.isArray(m?.version) && m.version.join('.')
  const repo = updateUrl(m?.repo)
  if (
    !version ||
    !versionPattern.test(version) ||
    typeof m.id !== 'string' ||
    !/^[a-z0-9_-]{1,64}$/.test(m.id) ||
    name !== m.id + '-' + version + extension ||
    (target.version && target.version !== version) ||
    (target.name && target.name !== name) ||
    (repo && repo.toLowerCase() !== updateUrl('https://github.com/' + target.base)?.toLowerCase())
  )
    throw new Error('githubIntegrity')
  return files
}

export async function github(
  input: string,
  signal: AbortSignal,
  download = fetch,
  current?: string,
): Promise<Files> {
  const target = githubSource(input)
  const { read, json } = reader(target.base, signal, download)
  const info = await json('releases/' + (target.version ? 'tags/v' + target.version : 'latest'))
  const version = stable(info)
  if (!version || (target.version && target.version !== version)) throw failed()
  if (current && compareVersions(version, current) <= 0) throw new Error('githubCurrent')
  const index = await json('contents/index.json?ref=dist', true)
  const entry = index?.versions?.[version]
  if (
    index?.format !== 1 ||
    typeof index.id !== 'string' ||
    !/^[a-z0-9_-]{1,64}$/.test(index.id) ||
    !entry ||
    entry.file !== index.id + '-' + version + extension ||
    (target.name && target.name !== entry.file) ||
    !Number.isSafeInteger(entry.size) ||
    entry.size < 1 ||
    typeof entry.sha256 !== 'string' ||
    !/^[a-f0-9]{64}$/.test(entry.sha256)
  )
    throw new Error('githubDist')
  check(entry.size)
  const asset = info.assets?.find((item: { name: string }) => item.name === entry.file)
  if (
    asset &&
    (asset.size !== entry.size || (asset.digest && asset.digest !== 'sha256:' + entry.sha256))
  )
    throw new Error('githubIntegrity')
  const bytes = await read('contents/' + entry.file + '?ref=dist', true)
  const hash = new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
  if (
    bytes.length !== entry.size ||
    Array.from(hash, (n) => n.toString(16).padStart(2, '0')).join('') !== entry.sha256
  )
    throw new Error('githubIntegrity')
  return verifyGithubManifest(await archive(bytes), entry.file, input)
}
