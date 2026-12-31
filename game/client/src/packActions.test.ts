import { expect, it } from 'vitest'
import { readActions } from './packActions'
import { defaults, valid } from './settings'

it('rejects foreign actions, hidden commands and colliding grants', () => {
  const action = { id: 'coast:bag', intent: 'inventory', label: 'bag' }
  const read = (...actions: object[]) =>
    readActions('coast', JSON.stringify({ format: 1, actions }), { bag: () => 'Bag' })
  expect(read(action)[0]?.label()).toBe('Bag')
  for (const invalid of [{ id: 'other:bag' }, { intent: 'save' }, { label: 'missing' }])
    expect(read({ ...action, ...invalid })).toEqual([])
  expect(read(action, action)).toEqual([])
  const options = {
    ...defaults,
    bindings: { 'coast:bag': { key: 'Mouse1', pad: '11' }, 'bay:bag': { key: 'KeyK', pad: '11' } },
  }
  expect(valid(options, ['coast:bag', 'bay:bag'])).toBe(false)
  expect(valid(options, ['bay:bag'])).toBe(true)
  expect(valid({ ...options, flight: 'KeyE' })).toBe(false)
})
