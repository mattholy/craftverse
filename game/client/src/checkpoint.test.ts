import { expect, it } from 'vitest'
import type { Play } from './generated/gpu.js'
import { snapshot, validatePlayer } from './checkpoint'

it('remaps v12 slots once and keeps same-named items distinct after reordering', () => {
  const ids = [
    'bay:item:brick',
    'craftverse:item:lamp',
    'craftverse:item:slate',
    'craftverse:item:brick',
  ]
  const host = {
    directory: () => JSON.stringify(ids),
    player: () => 'body',
    restore_player: () => true,
  } as unknown as Play
  const old = { slots: [7, 8, 7, 8, 7, 8, 7, 9, 8], selected: 7, body: 'body', yaw: 0, pitch: 0 }
  const camera = validatePlayer(host, old, true)
  expect(camera.slots[camera.selected]).toBe(2)
  expect(camera.slots[0]).toBe(3)
  camera.slots[0] = 0
  const current = JSON.parse(snapshot(host, camera))
  expect(current.slots[0]).toBe('bay:item:brick')
  ids.reverse()
  const restored = validatePlayer(host, current, false)
  expect(restored.slots[0]).toBe(3)
  expect(restored.slots[2]).toBe(0)
  expect(restored.selected).toBe(7)
  expect(() => validatePlayer(host, old, false)).toThrow()
  expect(() => validatePlayer(host, current, true)).toThrow()
  current.slots[0] = 'missing:item:brick'
  expect(() => validatePlayer(host, current, false)).toThrow()
})

it('converts v12 stack references only for unlocked players and rejects same-name blocks as items', () => {
  const id = 'craftverse:item:grass'
  let restored: string | undefined
  const host = {
    directory: () => JSON.stringify([id]),
    restore_player: () => true,
    restore_items: (value: string) => {
      restored = value
      return true
    },
  } as unknown as Play
  const stack = { item: 'craftverse:grass', count: 1 }
  const old = {
    yaw: 0,
    pitch: 0,
    selected: 0,
    slots: Array(9).fill(0),
    body: 'body',
    backpack: [stack],
    workshop: {
      chest: [stack],
      grid: [],
      kiln: { slots: [stack], output: null, elapsed: 0 },
      ground: [{ position: [1, 2, 3], stack }],
    },
  }
  const player = validatePlayer(host, old, true)
  expect(old.backpack[0]!.item).toBe('craftverse:grass')
  expect(player.workshop?.kiln.slots[0]?.item).toBe(id)
  expect(player.workshop?.ground[0]?.stack.item).toBe(id)
  expect(JSON.parse(restored!).backpack[0].item).toBe(id)
  const current = { ...player, body: 'body', slots: Array(9).fill(id) }
  for (const item of ['craftverse:grass', 'craftverse:block:grass']) {
    expect(() =>
      validatePlayer(host, { ...current, backpack: [{ item, count: 1 }] }, false),
    ).toThrow()
  }
})
