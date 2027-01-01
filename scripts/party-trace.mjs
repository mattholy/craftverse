// Drive the browser room authority, then replay exactly the same inputs against
// Play::open_host. Compare every response, including private checkpoint bytes.
import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { library } from '../game/client/library.ts'
import init, { Play } from '../game/client/src/generated/gpu.js'

await init({ module_or_path: readFileSync('game/client/src/generated/gpu_bg.wasm') })
const profiles = library(process.cwd(), 'tests/fixtures/games.json')
const digest = (value) => createHash('sha256').update(JSON.stringify(value)).digest('hex')

// Put the existing SDK devices on the build bar, provision materials and slow
// the machine enough to observe intermediate steps between network updates.
export function shoal() {
  const selection = structuredClone(profiles.shoal)
  const pack = selection.packages[0]
  const game = JSON.parse(pack.game)
  game.build.push('shoal:item:crate', 'shoal:item:compactor')
  game.fauna[1].stride = 240
  game.climate.rain = 20
  game.climate.weather = 60
  const book = JSON.parse(pack.files['data/workshop.json'])
  book.starts[0].items.push(
    { item: 'shoal:item:salt', count: 8 },
    { item: 'shoal:item:carrots', count: 4 },
  )
  book.processes[0].ticks = 30
  pack.game = JSON.stringify(game)
  pack.files['data/workshop.json'] = JSON.stringify(book)
  delete pack.digest
  pack.digest = digest(pack)
  return selection
}

export const coast = profiles.coast
export const alpha = 'player/alpha'
export const bravo = 'player/bravo'

export function room(selection = shoal(), { paused = true } = {}) {
  const steps = []
  const ids = new Map()
  const regions = new Map()
  let play
  let serial = 0
  const run = (name, ...args) => {
    const result = play[name](...args)
    if (name !== 'depart') assert.notEqual(result, undefined, name)
    steps.push([name, args, digest(result ?? null)])
    return result
  }
  const open = () => {
    play = Play.open(42n, true, JSON.stringify(selection))
    assert.ok(play)
    assert.ok(play.bind_actor('player/owner'))
    steps.push(['open'])
    assert.ok(run('bind_world', 'local:save:probe'))
    assert.doesNotMatch(run('package_lock'), /craftverse/)
  }
  const join = (key, saved = '') => {
    const id = String(++serial)
    assert.ok(run('admit', 'probe', key, id, saved, true))
    ids.set(key, id)
  }
  // Exclude the local owner marker, which has no dedicated-server equivalent.
  const pose = (key) => JSON.parse(run('pose_for', key, ids.get(key), NaN))
  const patch = (key) => JSON.parse(run('patch_for', key, ids.get(key)))
  const submit = (key, text, result) => {
    assert.equal(run('order', key, ids.get(key), text), result, text)
    return text
  }
  const order = (key, action, result = 'ok', at = pose(key)) =>
    submit(key, JSON.stringify({ n: at.last + 1, tick: at.tick, scope: at.scope, action }), result)
  const aim = (key, verb, slot, result) => {
    const at = pose(key)
    return order(key, { game: { verb, slot, yaw: at.yaw, pitch: at.pitch } }, result, at)
  }
  const look = (key, yaw, pitch, forward = 0) => {
    const { ack, tick } = pose(key)
    const data = { seq: ack + 1, tick, yaw, pitch, forward, right: 0, jump: false }
    assert.ok(run('drive', key, ids.get(key), JSON.stringify(data)))
  }
  const tick = (count = 1) => {
    for (let i = 0; i < count; i++) {
      // An active owner runs its own simulation. In a paused room the same
      // clock is advanced by party_tick, as on a dedicated server.
      let changed = false
      if (!paused) {
        for (let j = 0; j < 3; j++) changed = play.step(0, 0, 0, false, false, false) || changed
      }
      changed = play.party_tick(paused) || changed
      steps.push(['party_tick', [true], digest(changed)])
    }
  }
  const reconnect = (key) => {
    run('depart', key, ids.get(key))
    join(key)
  }
  const restart = () => {
    const records = JSON.parse(run('party_records'))
    for (const key of run('take_regions')) regions.set(key, run('region', key))
    play.free()
    open()
    for (const [key, data] of regions) assert.ok(run('restore_region', key, data))
    for (const key of ids.keys()) join(key, records[key])
  }
  const verify = () => {
    play.free()
    execFileSync(
      'cargo',
      [
        'run',
        '--locked',
        '--quiet',
        '--release',
        '-p',
        'craftverse-server',
        '--example',
        'party-replay',
      ],
      {
        input: JSON.stringify({ selection, steps }),
        stdio: ['pipe', 'inherit', 'inherit'],
      },
    )
  }
  open()
  join(alpha)
  join(bravo)
  return { run, ids, pose, patch, submit, order, aim, look, tick, reconnect, restart, verify }
}
