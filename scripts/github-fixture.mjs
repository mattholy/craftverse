import { createHash } from 'node:crypto'

export function stable(version) {
  return { tag_name: 'v' + version, draft: false, prerelease: false }
}

export function catalog(id, version, bytes) {
  const file = id + '-' + version + '.cvpack'
  const sha256 = createHash('sha256').update(bytes).digest('hex')
  return { format: 1, id, versions: { [version]: { file, size: bytes.length, sha256 } } }
}

// Exercise the actual GitHub API path and content negotiation without relying on GitHub in CI.
export async function mockDist(page, repo, id, version, bytes, latest = version) {
  const requests = []
  const headers = { 'Access-Control-Allow-Origin': '*' }
  const root = 'https://api.github.com/repos/' + repo + '/'
  await page.route(root + '**', (route) => {
    const path = route.request().url().slice(root.length)
    requests.push(path)
    if (path === 'releases/latest' || path === 'releases/tags/v' + latest)
      return route.fulfill({ json: stable(latest), headers })
    if (path === 'releases?per_page=100&page=1')
      return route.fulfill({
        json: [stable(latest), { ...stable('8.0.0'), prerelease: true }, stable(version)],
        headers,
      })
    if (path === 'releases/tags/v' + version)
      return route.fulfill({ json: stable(version), headers })
    if (route.request().headers().accept === 'application/vnd.github.raw+json') {
      if (path === 'contents/index.json?ref=dist')
        return route.fulfill({ json: catalog(id, version, bytes), headers })
      if (path === 'contents/' + id + '-' + version + '.cvpack?ref=dist')
        return route.fulfill({ body: bytes, headers, contentType: 'application/octet-stream' })
    }
    return route.fulfill({ status: 404, headers })
  })
  return requests
}
