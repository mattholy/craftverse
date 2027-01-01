import assert from 'node:assert/strict'
import { room, alpha, bravo } from './party-trace.mjs'

const { run, pose, patch, submit, order, aim, look, tick, restart, verify } = room()
const { scope, target } = pose(alpha)
const cycle = () => JSON.parse(run('region', 'simulation')).cycles[scope]
const bag = (key) => patch(key).bag
const count = (slots, item) => slots.reduce((n, s) => n + (s?.item === item ? s.count : 0), 0)
const salt = 'shoal:item:salt'
const brick = 'shoal:item:salt_brick'
const totals = () =>
  [bag(alpha), bag(bravo), cycle().ports[0].cargo].map((slots) => count(slots, salt))

tick()
// Two clients act on the same target and then race for the last item.
const place = { edit: { place: true, item: 'shoal:item:crate', target } }
order(alpha, place)
order(bravo, place, 'stale')
assert.equal(cycle().ports.length, 1)
assert.equal(patch(alpha).sum, patch(bravo).sum)
assert.deepEqual(totals(), [8, 8, 0])
for (const [from, to] of [
  [alpha, bravo],
  [bravo, alpha],
]) {
  tick()
  aim(from, 'insert', 1)
  aim(from, 'insert', 1, 'busy')
  assert.deepEqual(totals(), [7, 8, 1])
  tick()
  aim(to, 'extract', 1)
  aim(from, 'extract', 1, 'rejected')
  assert.deepEqual(totals(), from === alpha ? [7, 9, 0] : [8, 8, 0])
}

// Bad target, forged hit, unknown recipe, empty grid and an out-of-band
// command must leave the authoritative view intact. Valid crafting follows.
for (const [action, code] of [
  [{ edit: { place: false, item: '', target } }, 'stale'],
  ['strike', 'rejected'],
  [{ game: { verb: 'strike', slot: 0, yaw: 0, pitch: -0.48 } }, 'rejected'],
  [{ game: { verb: 'insert', slot: 1, yaw: 0.01, pitch: -0.48 } }, 'rejected'],
  [{ game: { recipe: 'shoal:recipe:absent' } }, 'rejected'],
  [{ game: 'craft' }, 'rejected'],
  [{ game: 'rest' }, 'rejected'],
]) {
  tick()
  const before = patch(alpha)
  order(alpha, action, code)
  const after = patch(alpha)
  assert.deepEqual(after.bag, before.bag)
  assert.equal(after.sum, before.sum)
  assert.deepEqual(after.devices, before.devices)
}
tick()
order(alpha, { game: { recipe: 'shoal:recipe:pack' } })
tick()
order(alpha, { game: 'craft' })
assert.equal(count(bag(alpha), salt), 5)
assert.equal(count(bag(alpha), brick), 1)
assert.equal(count(bag(alpha), 'shoal:item:wrap'), 1)

// Follow the spawned limpet into trade range with both players. Only the
// owner may trade, only after the wait, and only with the registered cost.
tick(40 - pose(alpha).tick)
const [at] = patch(alpha).mobs[0]
for (const key of [alpha, bravo]) look(key, -Math.PI / 2, -0.22, 1)
tick(4)
for (const key of [alpha, bravo]) {
  const { eye } = pose(key)
  const [x, y, z] = at.map((v, i) => v + 0.5 - eye[i])
  look(key, Math.atan2(z, x), Math.atan2(y, Math.hypot(x, z)))
}
aim(alpha, 'tame', 2)
tick()
aim(alpha, 'trade', 1, 'rejected')
tick(59)
const before = [bag(alpha), bag(bravo)]
aim(bravo, 'trade', 1, 'rejected')
aim(alpha, 'trade', 0, 'rejected')
assert.deepEqual([bag(alpha), bag(bravo)], before)
assert.equal(cycle().mobs[0].stock, 4)
tick()
const trade = aim(alpha, 'trade', 1)
const paid = run('party_records')
const privateState = cycle().mobs[0]
assert.ok(privateState.owner)
assert.equal(privateState.stock, 3)
assert.equal(count(bag(alpha), salt), 3)
assert.equal(count(bag(alpha), brick), 2)
assert.deepEqual(bag(bravo), before[1])

restart()
submit(alpha, trade, 'ok')
const altered = JSON.parse(trade)
altered.action.game.slot = 0
submit(alpha, JSON.stringify(altered), 'stale')
assert.equal(run('party_records'), paid)
assert.deepEqual(cycle().mobs[0], privateState)
assert.doesNotMatch(JSON.stringify(patch(bravo)), /owner|stock|ready|player\//)
const rejected = aim(alpha, 'trade', 1, 'rejected')
const advanced = run('party_records')
restart()
submit(alpha, trade, 'stale')
submit(alpha, rejected, 'rejected')
assert.equal(run('party_records'), advanced)
assert.deepEqual(cycle().mobs[0], privateState)
verify()
