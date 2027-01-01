import { test, expect } from 'vitest'
import { Replica } from './replica'
test('absolute poses survive gaps and reordering without using client coordinates as input', () => {
  const game = new Replica()
  const pose = (tick: number) =>
    game.motion(
      JSON.stringify({ tick, yaw: 1, pitch: 0, eye: [tick, 2, 3], peers: [], target: [] }),
    )
  pose(2)
  pose(9)
  pose(5)
  expect(game.pose.value?.eye).toEqual([9, 2, 3])
  game.drive = (p) =>
    expect(JSON.parse(p)).toEqual({
      tick: 9,
      seq: 1,
      forward: 1,
      right: 0,
      jump: false,
      yaw: 1,
      pitch: 0,
    })
  game.move(new Set(['KeyW']))
})
