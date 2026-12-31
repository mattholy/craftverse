import { expect, it } from 'vitest'
import { sounds } from './sound'
it('overrides only valid local IDs, then restores the lower sound when disabled', () => {
  const layer = (id: string, hz: number) => ({
    owner: 'test',
    raw: JSON.stringify({ format: 1, events: { place: id }, sounds: { 'test:a': hz } }),
  })
  const first = layer('test:a', 1000)
  expect(sounds([first, layer('test:a', 2000)]).place).toBe(2000)
  expect(
    sounds([first, layer('test:missing', 2000), layer('other:a', 900), layer('test:a', 9000)]),
  ).toEqual({ ...sounds([]), place: 1000 })
  expect(sounds([first]).place).toBe(1000)
})
