// The browser fetches public data without panel credentials. Only known SDK
// JSON paths go to the server, which independently validates the package.
type Files = Record<string, string>
const maxBytes = 8 * 1024 * 1024
const maxFiles = 2048
const supported =
  /^(?:(?:manifest|resource|game|ui|world)|data\/(?:blocks\/[a-z][a-z0-9_]*|workshop|worldgen)|ui\/(?:creative|panels|actions|sounds|theme)|localization\/(?:zh-CN|en-US))\.json$/
const decoder = new TextDecoder('utf-8', { fatal: true })
function check(count: number, bytes: number) {
  if (!count) throw new Error('packageInvalid')
  if (count > maxFiles || bytes > maxBytes) throw new Error('packageSize')
}

function portable(text: string): Files {
  const doc = JSON.parse(text)
  if (doc?.colors && doc.id) return { 'resource.json': text }
  if (Array.isArray(doc) && doc.length === 1 && doc[0]?.colors)
    return { 'resource.json': JSON.stringify(doc[0]) }
  const entries = Object.entries(doc)
  check(entries.length, 0)
  return Object.fromEntries(
    entries.map(([path, value]) => {
      if (!supported.test(path)) throw new Error('packageInvalid')
      return [path, typeof value === 'string' ? value : JSON.stringify(value)]
    }),
  )
}

export async function local(files: File[]): Promise<Files> {
  const file = files[0]
  if (!file) throw new Error('packageInvalid')
  if (!file.webkitRelativePath) {
    check(1, file.size)
    return portable(decoder.decode(await file.arrayBuffer()))
  }
  const items = files
    .map((f) => ({ file: f, path: f.webkitRelativePath.split('/').slice(1).join('/') }))
    .filter(({ path }) => supported.test(path))
  check(
    items.length,
    items.reduce((n, item) => n + item.file.size, 0),
  )
  return Object.fromEntries(
    await Promise.all(
      items.map(async ({ path, file }) => [path, decoder.decode(await file.arrayBuffer())]),
    ),
  )
}

function source(input: string) {
  const url = new URL(input)
  const [owner, repo, ...rest] = url.pathname.split('/').filter(Boolean)
  if (
    url.protocol !== 'https:' ||
    url.username ||
    url.password ||
    url.port ||
    !owner ||
    !repo ||
    ![owner, repo, ...rest].every((part) => /^[\w.-]+$/.test(part))
  )
    throw new Error('github')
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
    if (file?.endsWith('.json') && rest.length === 3) {
      if (route === 'download') return { base, kind, ref: 'tags/' + tag, path: file }
      if (route === 'latest' && tag === 'download') return { base, kind, ref: 'latest', path: file }
    }
    throw new Error('github')
  }
  if (kind && (!rest.length || !['tree', 'blob'].includes(kind))) throw new Error('github')
  const ref = rest.shift() ?? 'HEAD'
  if (kind === 'blob' && !rest.at(-1)?.endsWith('.json')) throw new Error('github')
  if (rest.at(-1) === 'manifest.json') {
    kind = 'tree'
    rest.pop()
  }
  return { base, ref, path: rest.join('/'), kind }
}

export async function github(input: string, signal: AbortSignal, download = fetch): Promise<Files> {
  const { base, ref, path, kind } = source(input)
  const api = 'https://api.github.com/repos/' + base
  const root = 'https://raw.githubusercontent.com/' + base + '/' + ref + '/'
  // Separate byte budget for the GitHub index. Verify actual streamed bytes
  // even if Content-Length and tree sizes are missing or inaccurate.
  const budget = { index: maxBytes, files: maxBytes }
  async function read(url: string, key: 'index' | 'files', asset = false) {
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
    const utf8 = new TextDecoder('utf-8', { fatal: true })
    let data = ''
    try {
      for (;;) {
        const { done, value } = await reader.read()
        if (done) break
        budget[key] -= value.byteLength
        if (budget[key] < 0) throw new Error('packageSize')
        data += utf8.decode(value, { stream: true })
      }
      return data + utf8.decode()
    } finally {
      await reader.cancel()
    }
  }

  async function release(route: string, name: string) {
    const info = JSON.parse(await read(api + '/releases/' + route, 'index'))
    if (info.draft || !Array.isArray(info.assets)) throw new Error('github')
    const choices = info.assets.filter((item: { name: string }) =>
      name ? item.name === name : item.name.endsWith('.json'),
    )
    // Never guess between attachments, or follow an arbitrary download URL.
    if (choices.length !== 1 || !Number.isSafeInteger(choices[0].id)) throw new Error('github')
    const { id, size } = choices[0]
    check(1, size)
    return portable(await read(api + '/releases/assets/' + id, 'files', true))
  }

  if (kind === 'releases') return release(ref, path)
  if (kind === 'blob') return portable(await read(root + path, 'files'))
  const index = JSON.parse(await read(api + '/git/trees/' + ref + '?recursive=1', 'index'))
  if (index.truncated || !Array.isArray(index.tree)) throw new Error('github')
  const prefix = path ? path + '/' : ''
  const paths: string[] = []
  let bytes = 0
  for (const item of index.tree) {
    if (item.type !== 'blob' || !item.path.startsWith(prefix)) continue
    const name = item.path.slice(prefix.length)
    if (!supported.test(name)) continue
    paths.push(name)
    bytes += item.size ?? 0
  }
  // A bare repository may distribute only built JSON bundles as releases.
  if (!kind && !paths.includes('manifest.json') && !paths.includes('resource.json'))
    return release('latest', '')
  check(paths.length, bytes)
  const result: Files = {}
  for (let offset = 0; offset < paths.length; offset += 6) {
    await Promise.all(
      paths.slice(offset, offset + 6).map(async (name) => {
        result[name] = await read(root + prefix + name, 'files')
      }),
    )
  }
  return result
}
