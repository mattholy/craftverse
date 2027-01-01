import { limit, paths, type Files, type Section } from './packs'

// A portable file is a JSON object keyed by the original SDK paths. Individual
// SDK JSON files can also be picked together without granting directory access.
export async function localPack(files: File[], kind: Section): Promise<Files> {
  if (
    !files.length ||
    files.length > paths[kind].length ||
    files.reduce((n, f) => n + f.size, 0) > limit
  )
    throw new Error()
  if (files.length === 1) return JSON.parse(await files[0]!.text())
  const data: Record<string, unknown> = {}
  for (const file of files) {
    const path = paths[kind].find((path) => path.split('/').at(-1) === file.name)
    if (!path || Object.hasOwn(data, path)) throw new Error()
    data[path] = JSON.parse(await file.text())
  }
  return data as unknown as Files
}

export function githubSource(input: string) {
  const url = new URL(input)
  const [user, repo, ...rest] = url.pathname.split('/').filter(Boolean)
  if (
    url.protocol !== 'https:' ||
    url.username ||
    url.password ||
    url.port ||
    !user ||
    !repo ||
    ![user, repo, ...rest].every((part) => /^[\w.-]+$/.test(part))
  )
    throw new Error()
  let file = false
  if (url.hostname === 'github.com') {
    if (!rest.length) rest.push('HEAD')
    else {
      const type = rest.shift()
      if (!rest.length || (type !== 'blob' && type !== 'tree')) throw new Error()
      file = type === 'blob'
    }
  } else if (url.hostname === 'raw.githubusercontent.com') file = true
  else throw new Error()
  if (file && (rest.length < 2 || !rest.at(-1)?.endsWith('.json'))) throw new Error()
  if (file && rest.at(-1) === 'manifest.json') {
    file = false
    rest.pop()
  }
  return { file, url: ['https://raw.githubusercontent.com', user, repo, ...rest].join('/') }
}

export async function githubPack(
  input: string,
  kind: Section,
  signal: AbortSignal,
): Promise<Files> {
  const source = githubSource(input)
  let remaining = limit
  async function read(path?: string) {
    const response = await fetch(path ? source.url + '/' + path : source.url, {
      credentials: 'omit',
      redirect: 'error',
      referrerPolicy: 'no-referrer',
      signal,
    })
    if (path === 'localization/en-US.json' && response.status === 404) return {}
    if (!response.ok || !response.body) throw new Error()
    const reader = response.body.getReader()
    const decoder = new TextDecoder('utf-8', { fatal: true })
    let text = ''
    try {
      while (true) {
        const { done, value } = await reader.read()
        if (done) break
        remaining -= value.byteLength
        if (remaining < 0) throw new Error()
        text += decoder.decode(value, { stream: true })
      }
      return JSON.parse(text + decoder.decode())
    } finally {
      await reader.cancel()
    }
  }
  if (source.file) return read()
  return Object.fromEntries(
    await Promise.all(paths[kind].map(async (path) => [path, await read(path)])),
  )
}
