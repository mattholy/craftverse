import { it, expect } from 'vitest'
import { empty } from './storage'
import { envelope } from './transfer'

it('exports only portable world metadata with an independently checked preview', async () => {
  const world = {
    id: crypto.randomUUID(),
    name: 'Hill',
    seed: '42',
    night: false,
    mode: 'creative' as const,
    privateKey: 'secret',
    folder: { name: '/Users/private' } as FileSystemDirectoryHandle,
  }
  const raw = await envelope(world, empty(), 'migration', [])
  expect(raw).not.toMatch(/private|secret|Users/)
  const header = JSON.parse(raw)
  expect(header.preview).toEqual({ name: 'Hill', seed: '42', players: 0, regions: 0 })
  expect(header.checksum).toMatch(/^[a-f0-9]{64}$/)
  expect(JSON.parse(header.head).id).toBe(world.id)
})
it('bounds outstanding writes for a 256 MiB stream and aborts before closing', async () => {
  const { pipeFrames } = await import('./transfer')
  let pending = 0,
    peak = 0,
    closed = false,
    aborted = false
  const start = process.memoryUsage().rss
  let rss = start
  async function* records() {
    for (let n = 0; n < 256; n++) {
      pending++
      peak = Math.max(peak, pending)
      yield new Uint8Array(1024 * 1024).fill(n)
    }
  }
  const sink = {
    async write() {
      await Promise.resolve()
      pending--
      rss = Math.max(rss, process.memoryUsage().rss)
    },
    async close() {
      closed = true
    },
    async abort() {
      aborted = true
    },
  } as unknown as FileSystemWritableFileStream
  const controller = new AbortController()
  await pipeFrames(records(), sink, controller.signal, () => {})
  console.info({ bytes: 256 * 1024 * 1024, start, rss, peak })
  expect(peak).toBe(1)
  expect(closed).toBe(true)
  closed = false
  await expect(
    pipeFrames(records(), sink, controller.signal, () => controller.abort()),
  ).rejects.toThrow()
  expect(aborted).toBe(true)
  expect(closed).toBe(false)
})

it('preserves the engine lock verbatim and refuses paths and authority fields', async () => {
  const { pinned } = await import('./pins')
  const world = {
    id: crypto.randomUUID(),
    name: 'A',
    seed: '42',
    mode: 'creative' as const,
    night: false,
  }
  const owner = { id: 'bell', version: '1.0.0', source: 'local', digest: 'fixture', gameplay: true }
  const lock = (pkg: object) => JSON.stringify({ format: 1, engine: '1.0.0', packages: [pkg] })
  const save = { ...empty(), revision: 1, recipe: '1', lock: lock(owner) }
  const header = JSON.parse(await envelope(world, save, 'migration', pinned(save.lock)))
  expect(JSON.parse(header.head).save.lock).toBe(save.lock)
  expect(header.packages[0].namespace).toBe('bell')
  expect(() => pinned(lock({ ...owner, id: 'bell:world:lagoon' }))).toThrow('cv:archive')
  expect(() => pinned(lock({ ...owner, source: '/Users/private' }))).toThrow()
  expect(() => pinned(lock({ ...owner, admin: true }))).toThrow()
})
