import assert from 'node:assert/strict'
import { room, shoal, alpha, bravo } from './party-trace.mjs'

const selection = shoal()
const game = JSON.parse(selection.packages[0].game)
const guard = game.fauna.find((m) => m.trial)
const { run, pose, patch, submit, order, aim, look, tick, reconnect, restart, verify } = room(
  selection,
  { paused: false },
)
const scope = pose(alpha).scope
const cycle = () => JSON.parse(run('region', 'simulation')).cycles[scope]
const count = (key) => patch(key).bag.find((s) => s?.item === guard.drop.item)?.count ?? 0
const shared = () => {
  const a = patch(alpha)
  const b = patch(bravo)
  for (const field of ['scope', 'tick', 'mobs', 'devices', 'weather', 'sum']) {
    assert.deepEqual(b[field], a[field], field)
  }
  // Only the public simulation effects, never package identity, ownership,
  // machine contents or the host's victory/serial records.
  for (const view of [a, b]) {
    assert.doesNotMatch(
      JSON.stringify(view),
      /shoal:entity:|player\/|"(cargo|process|serial|won|owner|stock|ready|slots|request)"/,
    )
  }
  return a
}

tick()
look(alpha, Math.PI, -0.65)
aim(alpha, 'trial', 2)
const at = cycle().mobs[0].at
assert.deepEqual(shared().mobs, [[at, guard.color, guard.hp]])
assert.equal(shared().weather.rain, true)
order(bravo, { game: { travel: 'shoal:world:clouds' } })
assert.equal(patch(bravo).mobs.length, 0)
assert.equal(patch(alpha).mobs.length, 1)
tick()
order(bravo, { game: { travel: scope } })
assert.equal(shared().mobs.length, 1)

// The host can compensate exactly four publication intervals of latency.
// Turning away after a captured hit must neither cancel it nor mint a new hit.
const expired = pose(alpha)
tick(5)
order(alpha, 'strike', 'rejected', expired)
assert.equal(shared().mobs[0][2], guard.hp)
tick()
const delayed = pose(alpha)
look(alpha, 0, -0.48)
tick(4)
order(alpha, 'strike', 'ok', delayed)
assert.deepEqual(shared().mobs, [[at, guard.trial.tint, 9]])
reconnect(bravo)
assert.deepEqual(shared().mobs, [[at, guard.trial.tint, 9]])
look(alpha, Math.PI, -0.65)
tick()
order(alpha, 'strike', 'rejected')
assert.equal(shared().mobs[0][2], 9)
tick(7)
for (const hp of [6, 3, 0]) {
  order(alpha, 'strike')
  assert.deepEqual(shared().mobs, hp ? [[at, guard.trial.tint, hp]] : [])
  if (hp) tick(8)
}
assert.equal(shared().weather.rain, false)
assert.equal(cycle().won, true)
tick()
const loot = order(alpha, { game: { pickup: 0 } })
order(bravo, { game: { pickup: 0 } }, 'rejected')
assert.deepEqual([count(alpha), count(bravo)], [guard.drop.count, 0])
restart()
submit(alpha, loot, 'ok')
order(alpha, { game: { pickup: 0 } }, 'rejected')
look(bravo, Math.PI, -0.65)
aim(bravo, 'trial', 2, 'rejected')
assert.equal(cycle().won, true)
assert.deepEqual([count(alpha), count(bravo)], [guard.drop.count, 0])

// Two players supply one unit each. Save mid-process and compare the elapsed
// steps when rejoining, the final product, and a second extraction attempt.
tick()
look(alpha, 0, -0.48)
look(bravo, 0, -0.48)
order(alpha, { edit: { place: true, item: 'shoal:item:compactor', target: pose(alpha).target } })
assert.equal(shared().devices[0][2], 0)
tick()
aim(alpha, 'insert', 1)
aim(bravo, 'insert', 1)
tick()
const progress = shared().devices
assert.equal(progress[0][2], 3)
assert.equal(cycle().ports[0].process.slots[0].count, 2)
restart()
assert.deepEqual(shared().devices, progress)
tick(4)
assert.equal(shared().devices[0][2], 15)
order(bravo, { game: { travel: 'shoal:world:clouds' } })
assert.deepEqual(patch(bravo).devices, [])
tick(5)
order(bravo, { game: { travel: scope } })
assert.equal(shared().devices[0][2], 0)
assert.equal(cycle().ports[0].process.output.item, guard.drop.item)
tick()
const claim = aim(bravo, 'extract', 1)
aim(alpha, 'extract', 1, 'rejected')
reconnect(bravo)
submit(bravo, claim, 'ok')
assert.deepEqual([count(alpha), count(bravo)], [guard.drop.count, 1])
assert.equal(cycle().ports[0].process.output, null)
verify()
