import { expect, it } from 'vitest'
import { readActions } from './packActions'
import { defaults, valid } from './settings'

it('rejects foreign actions, hidden commands and colliding grants', () => {
  const action = { id: 'coast:action:bag', intent: 'inventory', label: 'bag' }
  const read = (...actions: object[]) =>
    readActions('coast', JSON.stringify({ format: 1, actions }), { bag: () => 'Bag' })
  expect(read(action)[0]?.label()).toBe('Bag')
  for (const invalid of [
    { id: 'other:action:bag' },
    { id: 'coast:bag' },
    { id: 'coast:panel:bag' },
    { intent: 'save' },
    { label: 'missing' },
  ])
    expect(read({ ...action, ...invalid })).toEqual([])
  expect(read(action, action)).toEqual([])
  const options = {
    ...defaults,
    bindings: {
      'coast:action:bag': { key: 'Mouse1', pad: '11' },
      'bay:action:bag': { key: 'KeyK', pad: '11' },
    },
  }
  expect(valid(options, ['coast:action:bag', 'bay:action:bag'])).toBe(false)
  expect(valid(options, ['bay:action:bag'])).toBe(true)
  expect(valid({ ...options, jump: 'KeyE' })).toBe(false)
})
