import { execFileSync } from 'node:child_process'
import { mkdirSync, copyFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'

const target = 'wasm32-unknown-unknown'
const dir = 'game/client/src/generated'
execFileSync(
  'cargo',
  [
    'build',
    '--locked',
    '--release',
    '-p',
    'craftverse-engine',
    '-p',
    'craftverse-content',
    '-p',
    'craftverse-renderer',
    '--target',
    target,
  ],
  { stdio: 'inherit' },
)
mkdirSync(dir, { recursive: true })
execFileSync(
  'cargo',
  [
    'run',
    '--locked',
    '-p',
    'craftverse-wasm-bindings',
    '--',
    join(process.env.CARGO_TARGET_DIR ?? 'target', target, 'release', 'craftverse_renderer.wasm'),
    dir,
  ],
  { stdio: 'inherit' },
)
copyFileSync(
  join(process.env.CARGO_TARGET_DIR ?? 'target', target, 'release', 'craftverse_engine.wasm'),
  dir + '/engine.wasm',
)
copyFileSync(
  join(process.env.CARGO_TARGET_DIR ?? 'target', target, 'release', 'craftverse_content.wasm'),
  dir + '/terrain.wasm',
)
writeFileSync(
  dir + '/engine.js',
  `import url from './engine.wasm?url'
export async function load() {
  const response = await fetch(url)
  if (!response.ok) throw new Error('Engine HTTP ' + response.status)
  const buffer = await response.arrayBuffer()
  performance.mark('cv-init')
  const {instance} = await WebAssembly.instantiate(buffer)
  performance.measure('cv-wasm', 'cv-init')
  const api = instance.exports
  if (api.cv_abi?.() !== 1) throw new Error('Engine ABI mismatch: expected 1')
  const sha = new TextDecoder().decode(new Uint8Array(api.memory.buffer, api.cv_sha_ptr(), api.cv_sha_len()))
  if (sha !== __SHA__) throw new Error('Engine commit mismatch')
  const bytes = new Uint8Array(api.memory.buffer, api.cv_build_ptr(), api.cv_build_len())
  return new TextDecoder().decode(bytes)
}
`,
)
