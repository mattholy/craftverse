import { expect, test } from 'vitest'
import { Replica } from './replica'
import type { GuestPanel } from './panels'

const scope = 'shoal:world:inlet'
const target = [1, 2, 3, 0, 1, 0]
const item = 'shoal:item:timber'
const panel: GuestPanel = {
  kind: 'storage',
  block: 'shoal:block:crate',
  slots: [{ item, count: 8 }],
  backpack: Array(36).fill(null),
  output: null,
  progress: 0,
  revision: 7,
}
function setup() {
  const game = new Replica()
  const sent: unknown[] = []
  game.send = (packet) => sent.push(JSON.parse(packet))
  const motion = (tick: number, last: number, build = true, world = scope) => {
    const position = { eye: [0, 0, 0], yaw: 0, pitch: 0, peers: [], target }
    game.motion(JSON.stringify({ ...position, scope: world, tick, last, build }))
  }
  const patch = (tick: number, last: number, fields: Record<string, unknown> = {}) =>
    game.bulk(
      JSON.stringify({
        scope,
        tick,
        last,
        panel: null,
        base: 0,
        edits: [],
        revision: game.revision + 1,
        sum: 0,
        ...fields,
      }),
    )
  motion(1, 4)
  patch(1, 4)
  return { game, motion, patch, sent }
}

test('guest table clicks wait for a matching snapshot, pose and receipt in any order', () => {
  const { game, motion, patch, sent } = setup()
  game.selected.value = 8
  game.openPanel()
  expect(sent).toEqual([{ n: 5, tick: 1, scope, action: { panel: { open: { slot: 8, target } } } }])
  game.result('ok', 5)
  motion(2, 5)
  patch(2, 4)
  expect(game.pending.value).toBe(true)
  patch(3, 5, { panel })
  expect(game.pending.value).toBe(false)
  expect(game.panel.value).toEqual(panel)
  const action = { quick: ['grid', 0] as ['grid', number] }
  game.operate(action)
  game.operate(action)
  game.edit(true)
  expect(sent).toHaveLength(2)
  expect(sent[1]).toMatchObject({ n: 6, action: { panel: { table: { revision: 7, action } } } })
  patch(4, 6, { panel: { ...panel, revision: 8 } })
  game.closePanel()
  motion(4, 6)
  expect(sent).toHaveLength(2)
  game.result('rejected', 6)
  expect(sent[2]).toMatchObject({ n: 7, action: { panel: 'close' } })
  patch(5, 7)
  game.result('ok', 7)
  expect(game.pending.value).toBe(true)
  motion(6, 7)
  expect(game.pending.value).toBe(false)
  patch(6, 6, { panel })
  expect(game.panel.value).toBeUndefined()
  game.edit(false)
  expect(sent[3]).toMatchObject({ n: 8, action: { edit: { place: false, item: '8' } } })
})

test('revocation, scope changes and fresh sessions cannot revive old grants', () => {
  const { game, motion, patch, sent } = setup()
  game.openPanel()
  game.result('busy', 4)
  expect(game.pending.value).toBe(false)
  motion(2, 4)
  game.openPanel()
  patch(2, 5, { panel })
  expect(game.panel.value?.revision).toBe(7)
  motion(4, 5, false)
  game.result('ok', 5)
  expect(game.panel.value).toBeUndefined()
  expect(game.pending.value).toBe(false)
  patch(4, 5, { panel })
  expect(game.panel.value).toBeUndefined()
  game.openPanel()
  game.operate('craft')
  game.edit(true)
  expect(sent).toHaveLength(2)
  motion(6, 5)
  patch(5, 5, { panel })
  expect(game.panel.value).toBeUndefined()
  patch(7, 5, { panel })
  expect(game.panel.value?.revision).toBe(7)
  game.closePanel()
  game.result('ok', 6)
  motion(8, 6, true, 'shoal:world:beach')
  expect(game.panel.value).toBeUndefined()
  expect(game.pending.value).toBe(false)
  motion(10, 6)
  patch(9, 6, { panel })
  expect(game.panel.value).toBeUndefined()
  expect(new Replica().panel.value).toBeUndefined()
})

test('creative builders keep a permitted selection over full snapshots and inspect only', () => {
  const { game, motion, patch, sent } = setup()
  const second = 'shoal:item:crate'
  const creative = { creative: true, palette: [item, second], block: item }
  patch(2, 4, creative)
  expect(game.placed.value).toBe(item)
  game.placed.value = second
  patch(3, 4, { creative: true, block: item, base: game.revision })
  patch(4, 4, creative)
  expect(game.placed.value).toBe(second)
  game.edit(true)
  expect(sent[0]).toMatchObject({ action: { edit: { item: second } } })
  game.result('ok', 5)
  motion(5, 5)
  patch(5, 5, { ...creative, panel: { ...panel, revision: null } })
  expect(game.panel.value?.revision).toBeNull()
  game.operate('gather')
  expect(sent).toHaveLength(1)
  motion(6, 5, false)
  expect(game.placed.value).toBe('')
  expect(game.palette.value).toEqual([])
})

test('invalid inventory, panel and recipe data cannot replace an accepted snapshot', () => {
  const { game, patch } = setup()
  const crafting = { ...panel, kind: 'crafting', slots: Array(9).fill(null) }
  const recipe = {
    id: 'shoal:recipe:planks',
    inputs: [{ items: [item], count: 1 }, ...Array(8).fill(null)],
    output: { item, count: 2 },
    category: 'building',
    available: true,
  }
  for (const invalid of [
    { panel: { ...panel, slots: [{ item, count: 0 }] } },
    { panel: { ...panel, block: item } },
    { panel: { ...panel, backpack: Array(257).fill(null) } },
    { panel: { ...panel, cursor: { item, count: 9, durability: -1 } } },
    { panel: { ...panel, kind: 'processing', progress: 101 } },
    { panel: { ...crafting, recipes: [{ ...recipe, id: item }] } },
    { panel: { ...crafting, recipes: [{ ...recipe, inputs: [] }] } },
    { panel: { ...crafting, recipes: Array(513).fill(recipe) } },
    { panel, creative: true },
    { palette: [panel.block], creative: true },
    { bag: [{ item, count: -1 }] },
  ]) {
    patch(2, 4, invalid)
    expect(game.revision).toBe(1)
    expect(game.panel.value).toBeUndefined()
  }
  patch(3, 4, { panel: { ...crafting, recipes: Array(265).fill(recipe) } })
  expect(game.panel.value?.recipes).toHaveLength(265)
  patch(4, 4, { panel: crafting })
  expect(game.panel.value?.recipes).toEqual([])
})

test('guest workbench accepts a large book and rejects oversized snapshots atomically', () => {
  const { game, patch } = setup()
  const inputs = Array(9).fill({ items: [item], count: 1 })
  const recipes = Array.from({ length: 200 }, (_, i) => ({
    id: `shoal:recipe:brick_${i}`,
    inputs,
    output: { item, count: 4 },
    category: 'building',
    available: true,
  }))
  const crafting = { ...panel, kind: 'crafting', slots: Array(9).fill(null), recipes }
  expect(JSON.stringify(recipes).length).toBeGreaterThan(64 * 1024)
  patch(2, 4, { panel: crafting })
  expect(game.panel.value?.recipes).toHaveLength(200)
  const larger = recipes.map((r) => ({
    ...r,
    inputs: Array(9).fill({ items: [item, item, item, item, item, item], count: 1 }),
  }))
  expect(JSON.stringify(larger).length).toBeGreaterThan(208 * 1024)
  patch(3, 4, { panel: { ...crafting, recipes: larger, revision: 8 } })
  expect(game.panel.value?.revision).toBe(7)
})

test('guest model updates replace a shape without changing its color and reject hidden cells', () => {
  const { game, patch } = setup()
  const at = [0, 0, 0]
  const closed = [[2, 6, 7, 14, 9, 9]]
  const open = [
    [0, 6, 1, 2, 9, 7],
    [14, 6, 1, 16, 9, 7],
  ]
  patch(2, 4, { edits: [[0, 0, 0, 0]], models: [[at, closed]] })
  expect(game.models.value.get('0,0,0')).toEqual(closed)
  patch(3, 4, { base: 2, models: [[at, open]] })
  expect(game.models.value.get('0,0,0')).toEqual(open)
  for (const models of [
    [[[0, 0, 1], closed]],
    [[at, [[0, 0, 0, 17, 16, 16]]]],
    [[at, []]],
    [
      [at, open],
      [at, closed],
    ],
  ]) {
    patch(4, 4, { base: 3, models })
    expect(game.revision).toBe(3)
    expect(game.models.value.get('0,0,0')).toEqual(open)
  }
  patch(5, 4, { base: 3, edits: [[0, 0, 0, -1]] })
  expect(game.models.value.size).toBe(0)
})

test('only the held container targets liquid, digging keeps its own ray', () => {
  const { game, sent } = setup()
  const water = [1, 3, 3, 0, 1, 0]
  const pose = { ...game.pose.value, tick: 2, liquidUse: { slots: [2], target: water } }
  game.motion(JSON.stringify(pose))
  expect(game.useTarget).toEqual(target)
  game.selected.value = 2
  expect(game.pose.value?.target).toEqual(target)
  game.openPanel()
  expect(sent).toMatchObject([{ action: { panel: { open: { slot: 2, target: water } } } }])
  game.motion(JSON.stringify({ ...pose, tick: 3, liquidUse: { slots: [9], target: water } }))
  expect(game.pose.value?.tick).toBe(2)
})
