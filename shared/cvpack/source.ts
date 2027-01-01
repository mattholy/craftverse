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

function source(input: string) {
  // Reject traversal and credentials before URL normalization can discard
  // them, including empty userinfo, query and fragment delimiters.
  if (
    typeof input !== 'string' ||
    input.length > 2048 ||
    !/^https:\/\/(?:github\.com|raw\.githubusercontent\.com)\/[\w.-]+(?:\/[\w.-]+)+\/?$/.test(input)
  )
    throw new Error('github')
  const url = new URL(input)
  const [owner, repo, ...rest] = url.pathname.split('/').filter(Boolean)
  if (url.href !== input || !owner || !repo) throw new Error('github')
  const base = owner + '/' + repo
  let kind
  if (url.hostname === 'github.com') kind = rest.shift()
  else if (url.hostname === 'raw.githubusercontent.com') kind = 'blob'
  else throw new Error('github')
  if (kind === 'releases') {
    const [route, tag, file] = rest
    if (!route || (route === 'latest' && rest.length === 1))
      return { base, kind, ref: 'latest', path: '' }
    if (route === 'tag' && tag && rest.length === 2)
      return { base, kind, ref: 'tags/' + tag, path: '' }
    if (file?.endsWith(extension) && rest.length === 3) {
      if (route === 'download') return { base, kind, ref: 'tags/' + tag, path: file }
      if (route === 'latest' && tag === 'download') return { base, kind, ref: 'latest', path: file }
    }
    throw new Error('github')
  }
  if (kind && (!rest.length || !['tree', 'blob'].includes(kind))) throw new Error('github')
  const ref = rest.shift() ?? 'HEAD'
  if (kind === 'blob' && !rest.at(-1)?.endsWith(extension)) throw new Error('github')
  return { base, ref, path: rest.join('/'), kind }
}

export function validSource(input: string) {
  try {
    source(input)
    return true
  } catch {
    return false
  }
}

export async function github(input: string, signal: AbortSignal, download = fetch): Promise<Files> {
  const { base, ref, path, kind } = source(input)
  const api = 'https://api.github.com/repos/' + base
  const root = 'https://raw.githubusercontent.com/' + base + '/' + ref + '/'
  // Bound both the index and compressed body even when the advertised
  // length is absent or inaccurate. The ZIP reader limits inflated bytes.
  async function read(url: string, asset = false) {
    const reply = await download(url, {
      credentials: 'omit',
      redirect: asset ? 'follow' : 'error',
      headers: asset ? { Accept: 'application/octet-stream' } : undefined,
      referrerPolicy: 'no-referrer',
      signal,
    })
    if (!reply.ok || !reply.body) throw new Error('github')
    if (
      reply.redirected &&
      ![
        'https://release-assets.githubusercontent.com',
        'https://objects.githubusercontent.com',
      ].includes(new URL(reply.url).origin)
    )
      throw new Error('github')
    const reader = reply.body.getReader()
    const parts: Uint8Array[] = []
    let size = 0
    try {
      check(Number(reply.headers.get('content-length')))
      for (;;) {
        const { done, value } = await reader.read()
        if (done) break
        size += value.byteLength
        check(size)
        parts.push(value)
      }
    } finally {
      await reader.cancel()
    }
    const bytes = new Uint8Array(size)
    let offset = 0
    for (const part of parts) {
      bytes.set(part, offset)
      offset += part.length
    }
    return bytes
  }
  async function index(url: string) {
    return JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(await read(url)))
  }
  async function release(route: string, name: string) {
    const info = await index(api + '/releases/' + route)
    if (info.draft || (route === 'latest' && info.prerelease) || !Array.isArray(info.assets))
      throw new Error('github')
    const choices = info.assets.filter((item: { name: string }) =>
      name ? item.name === name : item.name.endsWith(extension),
    )
    // Never guess between attachments, or follow an arbitrary download URL.
    if (choices.length !== 1 || !Number.isSafeInteger(choices[0].id)) throw new Error('github')
    const { id, size } = choices[0]
    check(size)
    return archive(await read(api + '/releases/assets/' + id, true))
  }

  if (kind === 'releases') return release(ref, path)
  if (kind === 'blob') return archive(await read(root + path))
  const repo = await index(api + '/git/trees/' + ref + '?recursive=1')
  if (repo.truncated || !Array.isArray(repo.tree)) throw new Error('github')
  const prefix = path ? path + '/' : ''
  const candidates = repo.tree.filter(
    (entry: { type: string; path: string }) =>
      entry.type === 'blob' && entry.path.startsWith(prefix) && entry.path.endsWith(extension),
  )
  if (!kind && !candidates.length) return release('latest', '')
  if (candidates.length !== 1) throw new Error('github')
  const item = candidates[0]
  if (
    !item.path
      .split('/')
      .every((part: string) => /^[\w.-]+$/.test(part) && part !== '.' && part !== '..')
  )
    throw new Error('github')
  check(item.size)
  return archive(await read(root + item.path))
}
