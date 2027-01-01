import assert from 'node:assert/strict'
import { archive, unpack } from '../shared/cvpack/archive.ts'
import { cvpack } from './cvpack-fixture.mjs'
const files = { 'manifest.cv.json': '{"type":"resource"}', 'ui/theme.json': '{"title":"薄雾"}' }
for (const bytes of [archive(files), cvpack(files), cvpack(files, true)]) {
  assert.deepEqual(await unpack(bytes), files)
  await assert.rejects(unpack(bytes.subarray(0, -2)))
}
for (const path of [
  '../manifest.cv.json',
  'ui/../file.json',
  '/a.json',
  'nested\\path.json',
  'a.js',
]) {
  await assert.rejects(unpack(cvpack({ ...files, [path]: '{}' })))
}
await assert.rejects(unpack(cvpack({ 'resource.cv.json': '{}' })))
await assert.rejects(
  unpack(cvpack({ 'manifest.cv.json': ' '.repeat(8 * 1024 * 1024 + 1) })),
  /packageSize/,
)
await assert.rejects(unpack(cvpack({ 'manifest.json': '{}' })))
await assert.rejects(unpack(cvpack({ ...files, 'manifest.json': '{}' })))
await assert.rejects(unpack(cvpack({ ...files, 'Manifest.cv.json': '{}' })))
const corrupt = archive(files)
corrupt[45] ^= 1
await assert.rejects(unpack(corrupt))
const duplicate = Buffer.from(archive({ 'manifest.cv.json': '{}', 'resource.cv.json': '{}' }))
await assert.rejects(
  unpack(
    Buffer.from(
      duplicate.toString('latin1').replaceAll('resource.cv.json', 'manifest.cv.json'),
      'latin1',
    ),
  ),
)
const overlap = archive(files)
const offsets = new DataView(overlap.buffer)
const firstRecord = offsets.getUint32(overlap.length - 6, true)
offsets.setUint32(firstRecord + 46 + 'manifest.cv.json'.length + 42, 0, true)
await assert.rejects(unpack(overlap))
console.log('cvpack import/export, damaged, duplicate, unsafe and oversized archives checked')
