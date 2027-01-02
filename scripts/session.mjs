import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { library } from '../game/client/library.ts'
import init, { Play } from '../game/client/src/generated/gpu.js'

await init({ module_or_path: readFileSync('game/client/src/generated/gpu_bg.wasm') })
const profiles = library(process.cwd(), process.env.CV_GAME_CONFIG)
const move = (i, j, group = 'grid') => ({
  move: { from: ['backpack', i], to: [group, j], one: true },
})
const bay = [move(1, 0), 'craft', move(2, 1), 'craft', { place: 'bay:item:brick' }]
const coast = [
  { move: { from: ['backpack', 0], to: ['grid', 0], one: false } },
  'craft',
  { move: { from: ['grid', 0], to: ['backpack', 2], one: false } },
  move(2, 0, 'kiln'),
  move(2, 0, 'kiln'),
  { ticks: 3 },
  'collect',
  'collect',
  { place: 'coast:item:salt_brick' },
]
const shoal = [
  { ticks: 600 },
  { dig: '1' },
  ...Array(4).fill({ dig: '0' }),
  move(1, 0),
  move(1, 0),
  move(1, 0),
  'craft',
]
const mist = [
  ...Array(24).fill({ dig: '0' }),
  move(0, 0),
  'craft',
  move(0, 0),
  'craft',
  move(0, 0),
  move(1, 1),
  'craft',
  { ticks: 1 },
  { place: '1' },
  { dig: '0' },
  ...Array(3).fill({ dig: '2' }),
  { eat: 0 },
  { eat: 0 },
  { dispel: 'mist:effect:foam' },
  { dispel: 'mist:effect:foam' },
  { eat: 0 },
  { ticks: 179 },
]
const dune = [{ dig: 'shoal:item:salt_brick' }]
const cases = { dune, duneReverse: dune, bay, reverse: bay, coast, shoal, mist, mistReverse: mist }
const rejected = new Set(['missing'])
if (profiles.shoal) {
  const broken = structuredClone(profiles.shoal)
  const files = broken.packages[0].files
  const book = JSON.parse(files['data/workshop.json'])
  book.gathering.tables[0].drops[0].stack.item = 'shoal:item:missing'
  files['data/workshop.json'] = JSON.stringify(book)
  profiles.missingDrop = broken
  rejected.add('missingDrop')
}
if (profiles.coast) {
  for (const [key, overrides] of Object.entries({
    missingTemplate: { template: 'coast:template:absent' },
    undeclared: { start: 'craftverse:start:starter' },
    forged: { admin: true },
    invalidMode: { modes: ['survival'] },
  })) {
    const bad = structuredClone(profiles.coast)
    const pack = bad.packages[0]
    pack.game = JSON.stringify({ ...JSON.parse(pack.game), ...overrides })
    if (key === 'undeclared') {
      bad.packages.push(...profiles.default.packages)
      bad.roots.craftverse = '*'
    }
    profiles[key] = bad
    rejected.add(key)
  }
}
const results = new Map()
for (const [name, selection] of Object.entries(profiles)) {
  const actions = cases[name] ?? [
    { quick: ['backpack', 0] },
    { quick: ['backpack', 9999] },
    'craft',
  ]
  // Mist needs an earth-tagged block and a bulb. Seed 8 targets natural moss.
  const seed = actions === mist ? 8 : 42
  const input = { selection, seed, creative: actions !== shoal && actions !== mist, actions }
  const expected = JSON.parse(
    execFileSync(
      'cargo',
      ['run', '--locked', '-q', '-p', 'craftverse-headless', '--example', 'session'],
      { input: JSON.stringify(input) },
    ),
  )
  const open = () => Play.open(BigInt(seed), input.creative, JSON.stringify(selection))
  const play = open()
  if (rejected.has(name)) {
    assert.equal(play, undefined)
    assert.deepEqual(expected, { error: 'dependency' })
    continue
  }
  assert.ok(play, name)
  assert.ok(play.bind_world('local:save:probe'))
  const epoch = play.epoch()
  const outcomes = actions.map((a) => {
    if (a.dig) {
      play.step(0, 0, 0, false, false, false)
      const event = play.request_edit(0, -0.48, false, a.dig)
      const outcome = play.commit_edit(event)
      assert.equal(play.commit_edit(event), 'stale')
      return outcome
    }
    if (a.place) {
      const event = play.request_edit(0, -0.48, true, a.place)
      const result = play.commit_edit(event)
      assert.equal(play.commit_edit(event), 'stale')
      return result
    }
    if (a.ticks) {
      for (let i = 0; i < a.ticks; i++) play.step(0, 0, 0, false, false, false)
      return 'ok'
    }
    return play.command(epoch, JSON.stringify(a))
  })
  const regions = play.take_regions().map((k) => play.region(k))
  if (actions === dune) {
    assert.deepEqual(outcomes, ['ok'])
    assert.equal(JSON.parse(regions[0])[1][0][1], null)
    assert.deepEqual(JSON.parse(play.recipe()).worldgen.versions, { dune: 1, shoal: 1 })
  } else if (actions === mist) {
    assert.deepEqual(outcomes.slice(23), [
      ...Array(10).fill('ok'),
      'denied',
      'working',
      'working',
      'ok',
      'ok',
      'ok',
      'ok',
      'rejected',
      'ok',
      'ok',
    ])
    const view = JSON.parse(play.inventory_view())
    assert.equal(view.items.backpack[2].durability, 11)
    assert.equal(view.experienceOnly, true)
    assert.equal(view.growth, null)
    assert.equal(view.items.workshop.life.xp, 0)
    assert.equal(view.items.workshop.life.claimed, false)
    assert.equal(view.items.workshop.life.effects['mist:effect:foam'].remaining, 1)
    assert.equal(view.vitals.air[1], 14)
  } else if (actions === shoal) {
    assert.deepEqual(outcomes, [
      'ok',
      'denied',
      'working',
      'working',
      'working',
      'ok',
      'ok',
      'ok',
      'ok',
      'ok',
    ])
    const view = JSON.parse(play.inventory_view())
    assert.deepEqual(view.vitals, { health: [20, 20], air: [10, 10] })
    assert.deepEqual(Object.keys(view.items.workshop.life.values), [
      'shoal:attribute:breath',
      'shoal:attribute:heart',
    ])
    assert.equal(JSON.parse(play.items()).backpack[0].durability, 7)
    assert.equal(JSON.parse(play.items()).backpack[1].item, 'shoal:item:salt_brick')
    assert.equal(regions.length, 2)
  } else if (actions === bay) {
    assert.deepEqual(outcomes, ['ok', 'rejected', 'ok', 'ok', 'ok'])
    assert.deepEqual(JSON.parse(play.items()).backpack[7], { item: 'bay:item:brick', count: 1 })
    assert.equal(JSON.parse(regions[0])[1][0][1].properties.finish, 'polished')
  } else if (actions === coast) {
    assert.deepEqual(outcomes, ['ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'ok', 'rejected', 'ok'])
    assert.deepEqual(JSON.parse(play.items()).backpack[0], {
      item: 'coast:item:salt_brick',
      count: 2,
    })
    assert.equal(play.instance(), 'coast:world:inlet')
    assert.equal(JSON.parse(regions[0])[1][0][1].id, 'coast:block:salt_brick')
    assert.doesNotMatch(play.package_lock() + play.items() + play.recipe(), /craftverse/)
  } else if (!cases[name]) assert.deepEqual(outcomes, ['ok', 'rejected', 'rejected'])
  results.set(name, expected)
  assert.deepEqual(
    { regions, items: play.items(), player: play.player(), lock: play.package_lock(), outcomes },
    expected,
  )
  play.close()
  assert.equal(play.command(epoch, '"craft"'), 'stale')
  play.free()
  const next = open()
  assert.equal(next.command(epoch, '"craft"'), 'stale')
  next.free()
  console.log(name, expected.lock, outcomes)
}

if (results.has('dune')) assert.deepEqual(results.get('dune'), results.get('duneReverse'))
if (results.has('mist')) assert.deepEqual(results.get('mist'), results.get('mistReverse'))
if (results.has('bay')) assert.deepEqual(results.get('bay'), results.get('reverse'))

if (process.argv.includes('--record')) {
  const { id, version, sha, base, files } = JSON.parse(
    readFileSync('game/client/dist/offline.json', 'utf8'),
  )
  assert.ok(id && version && sha)
  const locks = {}
  for (const name of [
    'default',
    'bay',
    'reverse',
    'coast',
    'shoal',
    'p08',
    'p09',
    'dune',
    'duneReverse',
    'mist',
    'mistReverse',
  ]) {
    const lock = JSON.parse(results.get(name).lock)
    for (const pkg of lock.packages)
      assert.ok(Object.keys(files).some((path) => path.includes(pkg.digest)))
    locks[name] = lock
  }
  const { mkdirSync, writeFileSync } = await import('node:fs')
  mkdirSync('dist/packages', { recursive: true })
  writeFileSync(
    'dist/packages/replay.json',
    JSON.stringify({ id, version, sha, base, locks, rejected: [...rejected] }, null, 2) + '\n',
  )
}
