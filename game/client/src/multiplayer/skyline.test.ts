import { expect, test } from 'vitest'
import { Replica } from './replica'

const home = 'example:world:home'
const lake = 'example:world:lake'
const hill = [[12, 9, 0, 0x881122]]
function pose(g: Replica, scope: string, tick: number) {
  g.motion(
    JSON.stringify({
      scope,
      tick,
      ack: 0,
      last: 0,
      eye: [0, 0, 0],
      yaw: 0,
      pitch: 0,
      target: [],
      peers: [],
    }),
  )
}
function patch(g: Replica, tick: number, revision: number, base: number, far?: unknown) {
  g.bulk(
    JSON.stringify({
      tick,
      revision,
      base,
      scope: home,
      far,
      edits: [[1, 1, 1, revision]],
      block: 'example:item:block',
      bag: [{ item: 'example:item:block', count: 4 }],
      travel: [home, lake],
      kiln: 3,
    }),
  )
}

test('near tiles win after loss and malformed or over-budget skyline data', () => {
  const g = new Replica()
  pose(g, home, 1)
  patch(g, 1, 1, 0)
  expect(g.far.value).toEqual([])
  patch(g, 2, 2, 1, hill)
  patch(g, 3, 4, 3, [])
  expect(g.far.value).toEqual(hill)
  patch(g, 8, 9, 0)
  expect(g.far.value).toEqual([])
  patch(g, 9, 10, 9, hill)
  patch(g, 7, 11, 10, [])
  expect(g.far.value).toEqual(hill)
  expect(g.revision).toBe(10)
  for (const malformed of [
    [['x', 2, 3, 0]],
    [[1, 2, 3, -1]],
    [[1, 2, 3, 0x1000000]],
    Array(290).fill(hill[0]),
  ]) {
    const n = g.revision + 1
    patch(g, n, n, n - 1, malformed)
    expect(g.tiles.value.get('1,1,1')?.[3]).toBe(n)
    expect(g.far.value).toEqual([])
  }
  patch(g, 19, 19, 0, hill)
  expect(g.far.value).toEqual(hill)
})

test('rapid return and a fresh world cannot resurrect the previous authorized view', () => {
  const first = new Replica()
  pose(first, home, 1)
  patch(first, 2, 1, 0, hill)
  pose(first, lake, 5)
  expect(first.far.value).toEqual([])
  expect(first.tiles.value.size).toBe(0)
  expect(first.bag.value).toEqual([])
  expect(first.travel.value).toEqual([])
  expect(first.kiln.value).toBe(0)
  expect(first.block).toBe('')
  pose(first, home, 10)
  patch(first, 8, 40, 0, hill)
  expect(first.revision).toBe(0)
  patch(first, 11, 41, 0, hill)
  const second = new Replica()
  pose(second, home, 1)
  patch(second, 1, 1, 0)
  expect(second.far.value).toEqual([])
  expect(first.far.value).toEqual(hill)
})
