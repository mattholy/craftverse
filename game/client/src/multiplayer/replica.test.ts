import { test, expect } from 'vitest'
import { Replica } from './replica'
test('absolute poses survive gaps and reordering without using client coordinates as input', () => {
  const game = new Replica()
  const pose = (tick: number) =>
    game.motion(
      JSON.stringify({
        scope: 'example:world:a',
        tick,
        yaw: 1,
        pitch: 0,
        eye: [tick, 2, 3],
        peers: [],
        target: [],
      }),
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
      sprint: true,
      crouch: false,
      crawl: false,
      yaw: 1,
      pitch: 0,
    })
  game.move(new Set(['KeyW', 'ShiftRight']))
})
test('delta gap waits for a full baseline; late scope cannot replace it', () => {
  const g = new Replica()
  const pose = (scope: string, tick: number) =>
    g.motion(
      JSON.stringify({ scope, tick, eye: [0, 0, 0], yaw: 0, pitch: 0, peers: [], target: [] }),
    )
  const patch = (scope: string, base: number, revision: number, tick: number) =>
    g.bulk(JSON.stringify({ scope, tick, revision, base, edits: [[0, 1, 2, revision]] }))
  pose('example:world:a', 1)
  patch('example:world:a', 0, 1, 1)
  patch('example:world:a', 2, 3, 4)
  expect(g.revision).toBe(1)
  patch('example:world:a', 0, 9, 9)
  expect(g.revision).toBe(9)
  pose('example:world:b', 10)
  patch('example:world:b', 0, 10, 10)
  patch('example:world:a', 0, 11, 11)
  expect(g.tiles.value.get('0,1,2')).toEqual([0, 1, 2, 10])
})
test('input round trip, late duplicates, gaps and recovery', () => {
  const game = new Replica()
  game.drive = () => {}
  const pose = (tick: number, time: number, ack: number) =>
    game.motion(
      JSON.stringify({
        scope: 'example:world:a',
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

test('early receipt never lets a second edit reuse the previous serial', () => {
  const game = new Replica()
  const sent: number[] = []
  game.send = (packet) => sent.push(JSON.parse(packet).n)
  const motion = (tick: number, last: number) =>
    game.motion(
      JSON.stringify({
        scope: 'example:world:a',
        tick,
        last,
        eye: [0, 0, 0],
        yaw: 0,
        pitch: 0,
        target: [],
        peers: [],
      }),
    )
  motion(1, 4)
  game.edit(false)
  game.result('ok')
  motion(2, 4)
  game.edit(true)
  expect(sent).toEqual([5])
  motion(4, 5)
  game.edit(true)
  expect(sent).toEqual([5, 6])
  motion(5, 6)
  expect(game.pending.value).toBe(true)
  game.result('ok')
  expect(game.pending.value).toBe(false)
})

test('rejects wrong content types before publishing a world or inventory', () => {
  const g = new Replica()
  const pose = (scope: string) =>
    g.motion(
      JSON.stringify({
        scope,
        tick: 1,
        eye: [0, 0, 0],
        yaw: 0,
        pitch: 0,
        peers: [],
        target: [],
      }),
    )
  pose('aerie:dimension:reef')
  expect(g.pose.value).toBeUndefined()
  const scope = 'aerie:world:reef'
  pose(scope)
  const patch = {
    scope,
    revision: 1,
    drops: [[[0.25, 2, 3], 0x4c4123]],
    falling: [[[0, 2.5, 3], 0xeac887]],
    base: 0,
    tick: 1,
    edits: [],
    block: 'aerie:item:reef',
    travel: [scope],
    bag: [{ item: 'aerie:item:reef', count: 2 }],
  }
  for (const bad of [
    { drops: [[[0, 1], 0x123456]] },
    { drops: [[[0, 1, 2], -1]] },
    { drops: Array(257).fill(patch.drops[0]) },
    { falling: Array(257).fill(patch.falling[0]) },
    { block: 'aerie:block:reef' },
    { travel: ['aerie:reef'] },
    { bag: [{ item: 'aerie:block:reef', count: 2 }] },
  ]) {
    g.bulk(JSON.stringify({ ...patch, ...bad }))
    expect(g.revision).toBe(0)
    expect(g.bag.value).toEqual([])
  }
  g.bulk(JSON.stringify(patch))
  expect(g.revision).toBe(1)
  expect(g.travel.value).toEqual([scope])
  expect(g.block).toBe(patch.block)
  expect(g.bag.value).toEqual(patch.bag)
  expect(g.drops.value).toEqual(patch.drops)
  expect(g.falling.value).toEqual(patch.falling)
  g.motion(JSON.stringify({ ...g.pose.value, scope: 'aerie:world:beach', tick: 2 }))
  expect(g.drops.value).toEqual([])
  expect(g.falling.value).toEqual([])
})
