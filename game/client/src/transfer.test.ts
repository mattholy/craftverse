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
