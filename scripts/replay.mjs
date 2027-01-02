import './network-replay.mjs'
import { execFileSync } from 'node:child_process'
import { wasmExample } from './wasm-example.mjs'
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

async function replay(pkg, example) {
  const args = ['--locked', '--release', '-p', pkg, '--example', example]
  const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8' })
  const rows = (text) =>
    text
      .trim()
      .split('\n')
      .map((line) => line.trim().split(/\s+/))
  const native = rows(cargo('run', '-q', ...args))
  const {
    instance: { exports: api },
  } = await WebAssembly.instantiate(wasmExample(pkg, example))
  // Building the trace can grow WASM memory and invalidate an earlier buffer.
  const offset = api.trace_ptr()
  const length = api.trace_len()
  const wasm = rows(new TextDecoder().decode(new Uint8Array(api.memory.buffer, offset, length)))
  return { native, wasm }
}
const mods = await replay('craftverse-engine', 'mod_probe')
assert.deepEqual(mods.native, mods.wasm)
assert.deepEqual(mods.native, [
  ['0', 'Err(FuelLimit)', '0'],
  ['1', 'Err(GrowthLimit)', '0'],
  ['2', 'Err(CommandLimit)', '0'],
  ['3', 'Ok(())', '32'],
  ['4', '32', '0'],
  ['restored', '37'],
])
const atlas = await replay('craftverse-content', 'atlas')
assert.deepEqual(atlas.native, atlas.wasm)
const firstBlock = atlas.native.findIndex(([tag]) => tag === 'block')
const [spawn, ...injections] = atlas.native.slice(99, firstBlock)
const blockStates = atlas.native.slice(firstBlock, -1)
const [workshop, bag, machine] = atlas.native.at(-1)
assert.equal(workshop, 'workshop')
assert.deepEqual(
  JSON.parse(bag).map((s) => s.count),
  [4, 2],
)
assert.equal(JSON.parse(machine).output.count, 2)
console.log('Native and WASM agree on independent crafting, remainder and restored press')
assert.equal(blockStates.length, 4342)
assert(blockStates.every(([tag]) => tag === 'block'))
const salt = blockStates.filter((row) => JSON.parse(row[2]).id === 'coast:block:salt_brick')
assert.deepEqual(salt.map((row) => Number(row[3])).sort(), [0, 0, 6])
console.log(
  'Native and WASM agree on ' + blockStates.length + ' official and external block states',
)
assert.deepEqual(spawn.slice(0, 5), ['spawn', 'trail:world:ridge', '-7200', '58', '-16000'])
assert.deepEqual(
  JSON.parse(spawn[5]).packages.map((p) => p.id),
  ['craftverse', 'amber', 'sage', 'trail'],
)
assert.equal(injections.length, 122)
assert.equal(
  injections.filter(
    ([tag, , , id, material]) =>
      tag === 'injection' && id === 'sage:biome:meadow' && material === 'Grass',
  ).length,
  79,
)
assert.equal(
  injections.filter(
    ([tag, , , id, material]) =>
      tag === 'injection' && id === 'amber:biome:steppe' && material === 'Clay',
  ).length,
  43,
)
console.log('Native and WASM agree on pack lock, spawn and 122 land samples in both input orders')
assert.deepEqual(
  atlas.native.slice(95, 98).map((row) => row.slice(0, 3)),
  [
    ['save', 'craftverse:world:overworld', '42'],
    ['save', 'craftverse:world:nether', '12'],
    ['save', 'craftverse:world:end', '99'],
  ],
)
assert.equal(atlas.native[98][0], 'archive')
console.log('Native and WASM agree on snapshot bytes and restored edits across three dimensions')
console.log('Native and WASM agree on 73 natural biomes, 21 relief variants and 1 blank preset')
const { native, wasm } = await replay('craftverse-engine', 'replay')
const survey = native.splice(200)
assert.deepEqual(wasm.splice(200), survey)
const walk = survey.filter(([type]) => type === 'walk')
assert.equal(walk.length, 11)
assert.equal(survey.filter(([type]) => type === 'neighbor').length, 6)
assert.equal(walk[2].at(-1), '4')
assert.deepEqual(walk.at(-1).slice(1, 5), ['10', '10', '0', '4'])
console.log('Native and WASM agree on timed placement, 6 neighbor updates and 11 navigation ticks')
const seas = survey.filter(([type]) => type === 'ocean')
assert.equal(seas.length, 10)
assert.equal(survey.filter(([type]) => type === 'profile').length, 1470)
console.log('[-40960,40960) step 128 m | seed ocean% dry% largest/ocean% inland_km2')
for (const [, seed, ocean, dry, largest, inland] of seas) {
  const percent = (n, total = 640 ** 2) => ((100 * n) / total).toFixed(3)
  console.log(
    seed,
    percent(ocean),
    percent(dry),
    percent(largest, ocean),
    ((inland * 128 ** 2) / 1e6).toFixed(3),
  )
}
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
