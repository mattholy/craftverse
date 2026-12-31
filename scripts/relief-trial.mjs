import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import assert from 'node:assert/strict'
const target = 'wasm32-unknown-unknown'
const args = ['--locked', '--release', '-p', 'craftverse-engine', '--example', 'relief_trial']
const native = JSON.parse(execFileSync('cargo', ['run', ...args]))
execFileSync('cargo', ['build', ...args, '--target', target])
const wasm = readFileSync(
  join(process.env.CARGO_TARGET_DIR ?? 'target', target, 'release/examples/relief_trial.wasm'),
)
const {
  instance: { exports: e },
} = await WebAssembly.instantiate(wasm, {})
const ptr = e.trace_ptr()
const raw = new TextDecoder().decode(new Uint8Array(e.memory.buffer, ptr, e.trace_len()))
assert.equal(raw, native.results)
for (const [i, trial] of JSON.parse(raw).entries()) {
  const bytes = e.memory.buffer.byteLength
  const start = performance.now()
  const digest = BigInt.asUintN(64, e.bench(i)).toString()
  const wasmNs = Math.round(((performance.now() - start) * 1e6) / 65536)
  assert.equal(digest, native.timing[i].digest)
  const failed = trial.rows
    .filter((r) => r.riverErrors || r.seam > 1 || r.rise < 1000 || r.maxStep > 1)
    .map((r) => r.seed)
  console.log(
    JSON.stringify({
      ...trial,
      failed,
      nativeNs: native.timing[i].ns,
      wasmNs,
      bytes,
      growth: e.memory.buffer.byteLength - bytes,
    }),
  )
  if (i === 0) assert.deepEqual(failed, [])
}
