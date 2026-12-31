import assert from 'node:assert/strict'
import { readFileSync } from 'node:fs'
import { execFileSync } from 'node:child_process'
import { library } from '../game/client/library.ts'
import init, { Play } from '../game/client/src/generated/gpu.js'

await init({ module_or_path: readFileSync('game/client/src/generated/gpu_bg.wasm') })
const profiles = library(process.cwd(), process.env.CV_GAME_CONFIG)
for (const [name, selection] of Object.entries(profiles)) {
  const actions = [{ quick: ['backpack', 0] }, { quick: ['backpack', 9999] }, 'craft']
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
  assert.ok(play, name)
  const epoch = play.epoch()
  const outcomes = actions.map((a) => play.command(epoch, JSON.stringify(a)))
  assert.deepEqual(outcomes, ['ok', 'rejected', 'rejected'])
  assert.deepEqual(
    { items: play.items(), player: play.player(), lock: play.package_lock(), outcomes },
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
