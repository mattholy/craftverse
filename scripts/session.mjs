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
const bay = [move(1, 0), 'craft', move(2, 1), 'craft', { place: 'bay:brick' }]
const cases = { bay, reverse: bay }
const rejected = new Set(['missing'])
const results = new Map()
for (const [name, selection] of Object.entries(profiles)) {
  const actions = cases[name] ?? [
    { quick: ['backpack', 0] },
    { quick: ['backpack', 9999] },
    'craft',
  ]
  const input = { selection, seed: 42, creative: true, actions }
  const expected = JSON.parse(
    execFileSync(
      'cargo',
      ['run', '--locked', '-q', '-p', 'craftverse-headless', '--example', 'session'],
      { input: JSON.stringify(input) },
    ),
  )
  const open = () => Play.open(42n, true, false, JSON.stringify(selection))
  const play = open()
  if (rejected.has(name)) {
    assert.equal(play, undefined)
    assert.deepEqual(expected, { error: 'dependency' })
    continue
  }
  assert.ok(play, name)
  assert.ok(play.bind_world('local:probe'))
  const epoch = play.epoch()
  const outcomes = actions.map((a) => {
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
  if (actions === bay) {
    assert.deepEqual(outcomes, ['ok', 'rejected', 'ok', 'ok', 'ok'])
    assert.deepEqual(JSON.parse(play.items()).backpack[7], { item: 'bay:brick', count: 1 })
    assert.equal(JSON.parse(regions[0])[1][0][1].properties.finish, 'polished')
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

if (results.has('bay')) assert.deepEqual(results.get('bay'), results.get('reverse'))
