import './baseline.mjs'
import assert from 'node:assert/strict'
import { readFileSync, globSync, existsSync } from 'node:fs'
import { dirname, resolve, basename, relative, sep } from 'node:path'
import Ajv from 'ajv/dist/2020.js'
import { marked } from 'marked'
import GithubSlugger from 'github-slugger'

const read = (file) => readFileSync(file, 'utf8')
const json = (file) => JSON.parse(read(file))
const ajv = new Ajv()
const validManifest = ajv.compile(json('mod_sdk/schemas/manifest.schema.json'))
const validBlock = ajv.compile(json('mod_sdk/schemas/block.schema.json'))
assert(
  validManifest(json('tests/fixtures/packs/bell/manifest.json')),
  ajv.errorsText(validManifest.errors),
)
const validUi = ajv.compile(json('mod_sdk/schemas/ui.schema.json'))
const validTheme = ajv.compile(json('mod_sdk/schemas/theme.schema.json'))
for (const id of ['pine', 'trail']) {
  const sample = json(`game/content/builtin/${id}/manifest.json`)
  assert(validManifest(sample) && sample.id === id)
}
for (const path of ['game/content/ui.json', 'game/content/builtin/trail/ui/panels.json']) {
  const ui = json(path)
  assert(validUi(ui), ajv.errorsText(validUi.errors))
  ui.panels[0].children[0].style = 'position:fixed'
  assert(!validUi(ui))
}
assert(validTheme(json('game/content/builtin/pine/ui/theme.json')))
assert(!validTheme({ format: 1, tokens: { surface: 'url(external)' } }))
const samples = json('tests/fixtures/packs/manifests.json')
for (const [group, cases] of Object.entries(samples)) {
  assert.deepEqual(
    new Set(cases.map((item) => item.type)),
    new Set(['mod', 'resource', 'shader', 'modpack']),
  )
  for (const item of cases)
    assert.equal(validManifest(item), group === 'valid', JSON.stringify(item))
}
function checkBlock(file, block, owner) {
  assert(validBlock(block), ajv.errorsText(validBlock.errors))
  assert.equal(
    block.id,
    owner + ':block:' + basename(file, '.json'),
    'namespace or filename mismatch',
  )
}
let blockCount = 0
for (const root of [
  'tests/fixtures/packs/wind-brick',
  'tests/fixtures/packs/salt-brick',
  'game/content',
]) {
  const pack = json(root + '/manifest.json')
  assert(validManifest(pack), ajv.errorsText(validManifest.errors))
  const blocks = globSync(root + '/data/blocks/*.json')
  assert(blocks.length)
  for (const file of blocks) {
    const block = json(file)
    checkBlock(file, block, pack.id)
    assert.throws(
      () => checkBlock(file, { ...block, id: 'wrong:block:' + basename(file, '.json') }, pack.id),
      /namespace/,
    )
    blockCount++
  }
}

const docs = globSync('**/*.md', {
  exclude: [
    'node_modules',
    '**/node_modules',
    'target',
    'design',
    'game/content/resources/mc',
    'game/content/resources/.mc',
    'game/content/resources/default/assets',
    '**/dist',
    '.git',
    'test-results',
    'playwright-report',
    'coverage',
  ],
})
const anchors = new Map()
const links = []
for (const file of docs) {
  const slugger = new GithubSlugger()
  const ids = new Set()
  anchors.set(resolve(file), ids)
  marked.walkTokens(marked.lexer(read(file)), (token) => {
    if (token.type === 'html') {
      for (const match of token.text.matchAll(/\s(?:href|src)\s*=\s*(["'])(.*?)\1/gi)) {
        links.push([file, match[2]])
      }
    }
    if (token.type === 'heading') ids.add(slugger.slug(token.text))
    if (token.type === 'link' || token.type === 'image') links.push([file, token.href])
  })
}
for (const [file, href] of links) {
  if (/^(?:[a-z]+:|\/\/)/i.test(href)) continue
  const [path, hash] = href.split('#')
  const target = path
    ? resolve(dirname(file), decodeURIComponent(path.split('?')[0]))
    : resolve(file)
  const [root] = relative(process.cwd(), target).split(sep)
  assert(root.toLowerCase() !== 'design', file + ' → ' + href + ' (design/ 仅供本地使用)')
  assert(existsSync(target), file + ' → ' + href)
  if (hash && target.endsWith('.md'))
    assert(anchors.get(target)?.has(decodeURIComponent(hash)), file + ' → ' + href)
}
console.log(
  docs.length +
    ' Markdown files, ' +
    links.length +
    ' links, ' +
    blockCount +
    ' blocks; negative namespace rejected',
)
