import { expect, it } from 'vitest'
import type { Play } from './generated/gpu.js'
import { snapshot, validatePlayer } from './checkpoint'

it('remaps v12 slots once and keeps same-named items distinct after reordering', () => {
  const ids = ['bay:brick', 'craftverse:lamp', 'craftverse:slate', 'craftverse:brick']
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
  expect(current.slots[0]).toBe('bay:brick')
  ids.reverse()
  const restored = validatePlayer(host, current, false)
  expect(restored.slots[0]).toBe(3)
  expect(restored.slots[2]).toBe(0)
  expect(restored.selected).toBe(7)
  expect(() => validatePlayer(host, old, false)).toThrow()
  expect(() => validatePlayer(host, current, true)).toThrow()
  current.slots[0] = 'missing:brick'
  expect(() => validatePlayer(host, current, false)).toThrow()
})
