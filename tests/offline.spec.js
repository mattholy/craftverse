import { test, expect } from '@playwright/test'
import { createHash } from 'node:crypto'
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
test('one scoped offline generation covers the full application', async ({ request, baseURL }) => {
  const { id, ...release } = await (await request.get('offline.json')).json()
  expect(id).toBe(hash(JSON.stringify(release)))
  expect(release.base).toBe(new URL(baseURL).pathname)
  const files = Object.keys(release.files)
  expect(files).toContain('index.html')
  expect(files.filter((n) => n.endsWith('.wasm')).length).toBeGreaterThanOrEqual(3)
  expect(files.some((n) => n.includes('save.worker-'))).toBe(true)
  for (const [name, digest] of Object.entries(release.files)) {
    expect(new URL(name, baseURL).href.startsWith(baseURL)).toBe(true)
    expect(hash(await (await request.get(name)).body())).toBe(digest)
  }
})
