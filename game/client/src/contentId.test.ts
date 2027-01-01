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
  expect(schema.pattern).toContain('(?:' + contentKinds.join('|') + ')')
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
