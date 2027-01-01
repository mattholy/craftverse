import { expect, it, vi } from 'vitest'
import type { Play } from './generated/gpu.js'
import { Saves } from './saves'
import { empty, type Batch, type Revision } from './storage'

it('keeps newer edits to the same region and retries only changed records', async () => {
  let dirty = ['surface/-1/2', 'surface/0/2']
  let value = 'first'
  const host = {
    take_regions: () => dirty.splice(0),
    region: () => value,
    directory: () => '[]',
    player: () => 'unchanged',
    party_records: () => '{}',
  } as unknown as Play
  const calls: Batch[] = []
  const write = vi.fn(async (batch: Batch) => {
    calls.push(batch)
    return { ...empty(), revision: batch.base.revision + 1 }
  })
  let finish!: (saved: Revision) => void
  write.mockImplementationOnce(
    (batch) =>
      new Promise((resolve) => {
        calls.push(batch)
        finish = resolve
      }),
  )
  const saves = new Saves(
    host,
    'player/' + 'A'.repeat(43),
    () => ({ yaw: 0, pitch: 0, slots: [], selected: 1 }),
    {
      world: { id: 'id', name: 'A', seed: '42', mode: 'creative', night: false },
      base: empty(),
      dir: {} as FileSystemDirectoryHandle,
      recipe: 'recipe',
    },
    write,
  )
  const first = saves.save()
  expect(saves.save()).toBe(first)
  dirty = ['surface/-1/2']
  value = 'next'
  saves.mark()
  expect(saves.status.value).toBe('saving')
  expect(calls[0]!.changes['surface/-1/2']).toBe('first')
  finish({ ...empty(), revision: 1 })
  expect(await first).toBe(true)
  expect(saves.status.value).toBe('dirty')
  write.mockRejectedValueOnce(new Error())
  expect(await saves.save()).toBe(false)
  expect(saves.status.value).toBe('failed')
  expect(await saves.save()).toBe(true)
  expect(calls[1]!.base.revision).toBe(1)
  expect(calls[1]!.changes).toEqual({ 'surface/-1/2': 'next' })
  expect(saves.status.value).toBe('saved')
  await saves.save()
  expect(write).toHaveBeenCalledTimes(3)
})
