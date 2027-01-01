import assert from 'node:assert/strict'
import { room, coast, alpha, bravo } from './party-trace.mjs'
import { Play } from '../game/client/src/generated/gpu.js'

// Unmodified P08.T18 root. Match the solo guest's fixed-rate steps, accepted
// and rejected operations, then compare both multiplayer hosts after each.
const solo = Play.open(42n, true, JSON.stringify(coast))
assert.ok(solo.bind_world('local:save:probe'))
const { run, pose, patch, order, look, tick, reconnect, verify } = room(coast)
const stored = new Map()
function same() {
  const player = JSON.parse(JSON.parse(run('party_records'))[alpha])
  const body = JSON.parse(player.body)
  delete body.receipts // Only network players need reliable order acknowledgements.
  assert.deepEqual(body, JSON.parse(solo.player()))
  assert.deepEqual(
    { backpack: player.backpack, workshop: player.workshop },
    JSON.parse(solo.items()),
  )
  assert.deepEqual(pose(alpha).eye, [...solo.eye()])
  assert.deepEqual(patch(alpha).bag, player.backpack)
  const regions = solo.take_regions()
  assert.deepEqual(run('take_regions'), regions)
  for (const key of regions) stored.set(key, solo.region(key))
  for (const [key, data] of stored) assert.equal(run('region', key), data)
}
function advance(forward = 0) {
  tick()
  for (let i = 0; i < 3; i++) solo.step(0, 0, 100 * forward, false, false, false)
}
function command(game, expected = 'ok') {
  advance()
  const result = solo.command(solo.epoch(), JSON.stringify(game))
  assert.equal(result, expected)
  order(alpha, { game }, result)
  same()
}

const start = pose(alpha).eye
look(alpha, 0, -0.48, 1)
for (let i = 0; i < 4; i++) advance(1)
look(alpha, 0, -0.48)
assert.notDeepEqual(pose(alpha).eye, start)
same()
command({ quick: ['backpack', 9999] }, 'rejected')
command({ recipe: 'coast:recipe:missing' }, 'rejected')
command({ recipe: 'coast:recipe:pack' })
command('craft')
command('craft', 'rejected')
const feed = { move: { from: ['backpack', 0], to: ['kiln', 0], one: true } }
command(feed)
command(feed)
command('collect')
command('collect', 'rejected')
for (const place of [true, false, true]) {
  advance()
  const { yaw, pitch, target } = pose(alpha)
  assert.deepEqual(target, [...solo.target(yaw, pitch)])
  const item = place ? 'coast:item:salt_brick' : ''
  const event = solo.request_edit(yaw, pitch, place, item)
  assert.ok(event)
  const result = solo.commit_edit(event)
  assert.equal(result, 'ok')
  order(alpha, { edit: { target, place, item } }, result)
  same()
}
assert.ok(stored.size)
const untouched = patch(bravo)
assert.deepEqual(pose(bravo).eye, start)
assert.notDeepEqual(untouched.bag, patch(alpha).bag)
reconnect(alpha)
same()
assert.deepEqual(patch(bravo).bag, untouched.bag)
solo.free()
verify()
