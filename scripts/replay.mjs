import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const discrete = [
  'tick',
  'marker',
  'x',
  'z',
  'yaw',
  'pitch',
  'dig',
  'place',
  'entity',
  'terrain',
  'height',
  'surface',
  'water',
  'temperature',
  'moisture',
]
const fields = [
  ...discrete,
  'alpha',
  'camera.x',
  'camera.z',
  'camera.yaw',
  'camera.pitch',
  'marker.position',
]
const tolerance = 1e-9

function compare(native, wasm) {
  assert.equal(native.length, 200)
  for (let i = 0; i < native.length; i++) {
    const a = native[i]
    const b = wasm[i]
    const where = 'tick ' + (i + 1)
    assert.equal(a.length, fields.length, where + ' native width')
    assert.equal(b?.length, fields.length, where + ' wasm width')
    assert.equal(a[0], String(i + 1), where + ' native tick')
    for (const [j, name] of fields.entries()) {
      // Keep signed coordinates and full-width random draws out of JS Number.
      const matches =
        j < discrete.length ? a[j] === b[j] : Math.abs(Number(a[j]) - Number(b[j])) <= tolerance
      if (!matches) throw new Error(where + ' ' + name + ' native=' + a[j] + ' wasm=' + b[j])
    }
  }
  assert.equal(wasm.length, native.length, 'extra WASM rows')
}

const args = ['--locked', '--release', '-p', 'craftverse-engine', '--example', 'replay']
const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8' })
const rows = (text) =>
  text
    .trim()
    .split('\n')
    .map((line) => line.trim().split(/\s+/))
const native = rows(cargo('run', '-q', ...args))
const build = cargo('build', ...args, '--target', 'wasm32-unknown-unknown', '--message-format=json')
const artifact = build
  .trim()
  .split('\n')
  .map((line) => JSON.parse(line))
  .find((m) => m.target?.name === 'replay' && m.executable)
const {
  instance: { exports: api },
} = await WebAssembly.instantiate(readFileSync(artifact.executable))
// Building the trace can grow WASM memory and invalidate an earlier buffer.
const offset = api.trace_ptr()
const length = api.trace_len()
const wasm = rows(new TextDecoder().decode(new Uint8Array(api.memory.buffer, offset, length)))
compare(native, wasm)
assert.equal(native[99][fields.indexOf('surface')], 'Snow')
assert.match(native[199][fields.indexOf('water')], /^Some\(\d+\)$/)

// Guard both comparison modes and the first mismatch diagnostic.
const changed = structuredClone(native)
changed[0][discrete.length] = String(Number(native[0][discrete.length]) + tolerance / 2)
compare(native, changed)
changed[4][8] = String(BigInt(native[4][8]) + 1n)
changed[6][fields.indexOf('camera.x')] = 'NaN'
assert.throws(() => compare(native, changed), /tick 5 entity /)
changed[4][8] = native[4][8]
assert.throws(() => compare(native, changed), /tick 7 camera.x /)
console.log('Native and WASM agree across 200 ticks, absolute tolerance ' + tolerance)
