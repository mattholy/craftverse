import { execFileSync } from 'node:child_process'
import { globSync, readFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const source = (path) => readFileSync(path, 'utf8')
const retired = /CV-0[1-7]\b/
const forbidden = /craftverse_content|content[\\/]|["'` ]craftverse:/
const privileged = /["'`]craftverse(?:["'`]|:)|content[\\/]/
for (const path of globSync(['game/engine/**/src/**/*.rs', 'server/src/**/*.rs'])) {
  const raw = source(path)
  assert.doesNotMatch(raw, retired, path)
  if (path.endsWith('/session/src/legacy.rs')) continue
  // Only omit top-level test bodies. Resume checking the next production item.
  const code = raw.replace(
    /^#\[(?:cfg\(test\)|test)\]\n(?:impl |mod |fn )[^\n]*\{[\s\S]*?^\}/gm,
    '',
  )
  if (path.endsWith('/session/src/v12.rs')) {
    assert.doesNotMatch(code, /craftverse_content|content[\\/]/, path)
  } else assert.doesNotMatch(code, forbidden, path)
}
for (const path of globSync('game/client/src/**/*.{vue,ts}')) {
  if (path.endsWith('.test.ts') || path.includes('/generated/')) continue
  const code = source(path)
  assert.doesNotMatch(code, retired, path)
  // The two seed probes are laboratory fixtures. Only the old hotbar decoder maps old names.
  if (path.endsWith('TerrainLab.vue') || path.endsWith('streaming/horizon.ts')) continue
  assert.doesNotMatch(code.replace("].map((id) => 'craftverse:item:' + id)", ']'), privileged, path)
}
assert.doesNotMatch(source('TODO.md'), retired)
for (const target of ['wasm32-unknown-unknown', undefined]) {
  const tree = execFileSync(
    'cargo',
    [
      'tree',
      '--locked',
      '--edges',
      'normal,build',
      '-p',
      'craftverse-session',
      '-p',
      'craftverse-renderer',
      '-p',
      'craftverse-headless',
      '-p',
      'craftverse-server',
      ...(target ? ['--target', target] : []),
    ],
    { encoding: 'utf8' },
  )
  assert.doesNotMatch(tree, /craftverse-content/)
}
assert.match("if (owner === 'craftverse') grant()", privileged)
assert.match('include_str!("../../../content/game.json")', forbidden)
console.log('Verified package boundaries for browser and native hosts')
