import { execFileSync } from 'node:child_process'
import assert from 'node:assert/strict'
import { wasmExample } from './wasm-example.mjs'

const pkg = 'craftverse-engine'
const example = 'network_probe'
const args = ['run', '--locked', '--release', '-q', '-p', pkg, '--example', example]
const native = execFileSync('cargo', args)
const {
  instance: { exports: api },
} = await WebAssembly.instantiate(wasmExample(pkg, example))
const ptr = api.trace_ptr()
assert.equal(api.trace_len(), native.length)
const wasm = Buffer.from(api.memory.buffer, ptr, native.length)
execFileSync('cargo', [...args, '--', 'verify'], { input: wasm })
wasm.set(native)
api.check()
console.log('Network replay OK', native.length)
