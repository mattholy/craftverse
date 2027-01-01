import { expect, test } from 'vitest'
import { contentKinds, contentName } from './contentId'
import schema from '../../../mod_sdk/schemas/content-id.schema.json'

test('content IDs use the SDK vocabulary and match both owner and kind', () => {
  const pattern = new RegExp(schema.pattern)
  for (const kind of contentKinds) {
    const id = `aerie:${kind}:reef`
    expect(pattern.test(id)).toBe(true)
    expect(contentName(id, kind, 'aerie')).toBe('reef')
    expect(contentName(id, kind, 'coast')).toBeUndefined()
    expect(contentName(id, kind === 'world' ? 'block' : 'world')).toBeUndefined()
  }
  expect(new Set(contentKinds).size).toBe(contentKinds.length)
  expect(schema.pattern).toContain(
    '(?:' + contentKinds.filter((kind) => kind !== 'permission').join('|') + ')',
  )
  for (const id of [
    'aerie:reef',
    'aerie::reef',
    'aerie:world:reef:a',
    'aerie:unknown:reef',
    'aerie:world:reef\n',
  ]) {
    expect(pattern.test(id)).toBe(false)
    expect(contentName(id, 'world')).toBeUndefined()
  }
})

test('fence group names respect the block definition length limit', () => {
  const name = 'a'.repeat(64)
  expect(contentName('coast:fence_group:' + name, 'fence_group')).toBe(name)
  expect(contentName('coast:fence_group:' + name + 'b', 'fence_group')).toBeUndefined()
})

test('UI identities and declared permissions use the public namespace rules', () => {
  const pattern = new RegExp(schema.pattern)
  for (const id of ['my-pack:ui:backpack', '9_world:permission:open-2', 'abc:permission:1']) {
    expect(pattern.test(id)).toBe(true)
    expect(contentName(id, id.includes(':ui:') ? 'ui' : 'permission')).toBe(id.split(':')[2])
  }
  for (const id of [
    'Upper:ui:backpack',
    'abc:permission:Open',
    'x'.repeat(65) + ':permission:open',
    'abc:permission:' + 'x'.repeat(65),
  ]) {
    expect(pattern.test(id)).toBe(false)
    expect(contentName(id, id.includes(':ui:') ? 'ui' : 'permission')).toBeUndefined()
  }
})
