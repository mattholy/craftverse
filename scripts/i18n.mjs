import assert from 'node:assert/strict'
import { globSync, readFileSync } from 'node:fs'
import { basename } from 'node:path'

const read = (file) => readFileSync(file, 'utf8')
function signature(data, file) {
  const keys = {}
  for (const [group, messages] of Object.entries(data)) {
    assert(messages && typeof messages === 'object' && !Array.isArray(messages), file + ' ' + group)
    for (const [name, value] of Object.entries(messages)) {
      const key = group + '.' + name
      assert(typeof value === 'string' && value.trim(), file + ' ' + key)
      const slot = /\{[a-zA-Z][a-zA-Z0-9_]*\}/g
      assert(!/[{}]/.test(value.replace(slot, '')), file + ' invalid placeholder in ' + key)
      keys[key] = (value.match(slot) ?? []).sort()
    }
  }
  return keys
}

function check(root) {
  const path = root + '/localization/'
  const base = signature(JSON.parse(read(path + 'zh-CN.json')), path + 'zh-CN.json')
  const files = globSync(path + '*.json')
  assert(files.some((file) => basename(file) === 'en-US.json'))
  for (const file of files) {
    assert.deepEqual(
      signature(JSON.parse(read(file)), file),
      base,
      file + ' keys or placeholders differ',
    )
  }
  console.log(root, Object.keys(base).length, 'messages in', files.length, 'languages')
  return base
}

const game = check('game')
const server = check('server')
const panel = check('server/panel')
const sources = [
  'game/client/src/**/*.{ts,vue}',
  'game/engine/renderer/src/**/*.rs',
  'scripts/wasm.mjs',
]
for (const file of globSync(sources, { exclude: ['**/generated/**', '**/*.test.ts'] })) {
  for (const [, code] of read(file).matchAll(/['"]cv:([\w-]+)/g)) {
    assert(Object.hasOwn(game, 'errors.' + code), file + ' unknown error ' + code)
  }
}
for (const [file, keys, section] of [
  ...globSync(['server/src/**/*.rs', 'server/panel/backend/*.rs']).map((file) => [
    file,
    file.endsWith('/console.rs') ? panel : server,
    file.endsWith('/console.rs') ? 'console' : 'server',
  ]),
  ['game/engine/headless/src/main.rs', game, 'cli'],
]) {
  for (const [, code] of read(file).matchAll(/messages\.(?:text|with_value)\("([\w-]+)"/g)) {
    assert(Object.hasOwn(keys, section + '.' + code), file + ' unknown message ' + code)
  }
}
