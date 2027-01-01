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
test('delta gap waits for a full baseline; late scope cannot replace it', () => {
  const g = new Replica()
  const pose = (scope: string, tick: number) =>
    g.motion(
      JSON.stringify({ scope, tick, eye: [0, 0, 0], yaw: 0, pitch: 0, peers: [], target: [] }),
    )
  const patch = (scope: string, base: number, revision: number, tick: number) =>
    g.bulk(JSON.stringify({ scope, tick, revision, base, edits: [[0, 1, 2, revision]] }))
  pose('a', 1)
  patch('a', 0, 1, 1)
  patch('a', 2, 3, 4)
  expect(g.revision).toBe(1)
  patch('a', 0, 9, 9)
  expect(g.revision).toBe(9)
  pose('b', 10)
  patch('b', 0, 10, 10)
  patch('a', 0, 11, 11)
  expect(g.tiles.value.get('0,1,2')).toEqual([0, 1, 2, 10])
})
test('input round trip, late duplicates, gaps and recovery', () => {
  const game = new Replica()
  game.drive = () => {}
  const pose = (tick: number, time: number, ack: number) =>
    game.motion(
      JSON.stringify({
        scope: 'a',
        tick,
        ack,
        yaw: 0,
        pitch: 0,
        eye: [1, 2, 3],
        target: [],
        peers: [],
      }),
      time,
    )
  pose(1, 0, 0)
  game.move(new Set(), 10)
  pose(3, 140, 1)
  expect(game.metrics.value.ping).toBe(130)
  expect(game.metrics.value.loss).toBe(50)
  game.move(new Set(), 150)
  pose(4, 210, 2)
  expect(game.metrics.value.jitter).toBeGreaterThan(0)
  pose(2, 220, 1)
  for (let i = 5; i <= 80; i++) pose(i, i * 50, 2)
  expect(game.metrics.value).toMatchObject({ loss: 0, tps: 20 })
})
