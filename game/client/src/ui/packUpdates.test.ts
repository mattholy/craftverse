import { expect, it, vi } from 'vitest'
import icon from '../../../builtin/trail/icon.png?inline'
import { createPackUpdates } from './packUpdates'
import { fromDocuments, type Entry, type Files } from './packs'

function deferred<T>() {
  let resolve!: (value: T) => void
  const promise = new Promise<T>((done) => {
    resolve = done
  })
  return { promise, resolve }
}

function pack(id: string, patch = 0, repo = 'https://github.com/example/' + id): Entry {
  return {
    files: fromDocuments({
      'manifest.cv.json': JSON.stringify({
        format: 1,
        id,
        name: id,
        version: [1, 0, patch],
        type: ['resource'],
        resources: ['theme'],
        short_desc: id,
        icon: 'assets/icon.png',
        repo,
      }),
      'assets/icon.png': icon.split(',')[1]!,
      'resources/ui/theme.json': JSON.stringify({ format: 1, tokens: { surface: '#16334a' } }),
    }),
    worlds: [],
  }
}

it('scans valid sources at the title, once per repo, comparing the highest installed version', async () => {
  const a = pack('sky', 10),
    old = pack('sky', 9),
    b = pack('clay'),
    next = pack('sky', 11)
  const entries = [a, old, b, pack('lost'), pack('local', 1, 'https://example.com/repo')]
  const fetchRelease = vi.fn(async (url: string) => {
    if (url.endsWith('/sky/releases/latest')) return next.files
    if (url.endsWith('/clay/releases/latest')) return pack('clay', 1).files
    throw new Error('offline')
  })
  const updates = createPackUpdates(fetchRelease)
  await updates.refresh(() => entries)
  expect(fetchRelease).toHaveBeenCalledTimes(3)
  expect(fetchRelease).toHaveBeenCalledWith(
    'https://github.com/example/sky/releases/latest',
    expect.any(AbortSignal),
    '1.0.10',
  )
  expect(updates.count.value).toBe(2)
  expect(updates.candidate(old.files)).toBeUndefined()
  expect(updates.candidate(a.files)).toBe(next.files)
  fetchRelease.mockRejectedValue(new Error('offline'))
  await updates.refresh(() => entries)
  expect(updates.count.value).toBe(2)
  updates.sync([...entries, next])
  expect(updates.count.value).toBe(1)
  fetchRelease.mockResolvedValueOnce(pack('other', 4).files)
  await updates.refresh(() => [b])
  expect(updates.count.value).toBe(0)
  fetchRelease.mockResolvedValueOnce(pack('clay', 2).files)
  await updates.refresh(() => [b])
  expect(updates.count.value).toBe(1)
  updates.sync([next])
  expect(updates.count.value).toBe(0)
})

it('rejects mismatched releases, downgrades and results from a superseded menu visit', async () => {
  const current = pack('lake', 2)
  const read = () => [current, pack('lake', 1)]
  const stale = deferred<Files>()
  const first = deferred<AbortSignal>()
  const source = vi.fn(async (_url: string, signal: AbortSignal) => {
    first.resolve(signal)
    return stale.promise
  })
  const updates = createPackUpdates(source)
  const scanning = updates.refresh(read)
  const signal = await first.promise
  for (const next of [
    pack('hill', 3),
    pack('lake', 3, 'https://github.com/other/lake'),
    pack('lake', 1),
    current,
  ]) {
    source.mockResolvedValueOnce(next.files)
    await updates.refresh(read)
    expect(updates.count.value).toBe(0)
  }
  expect(signal.aborted).toBe(true)
  stale.resolve(pack('lake', 4).files)
  await scanning
  expect(updates.count.value).toBe(0)
  const changed = deferred<Files>()
  const started = deferred<void>()
  source.mockImplementationOnce(async () => {
    started.resolve()
    return changed.promise
  })
  const last = updates.refresh(read)
  await started.promise
  updates.sync([])
  changed.resolve(pack('lake', 3).files)
  await last
  expect(updates.count.value).toBe(0)
})
