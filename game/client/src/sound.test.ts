import { expect, it } from 'vitest'
import { sounds } from './sound'
it('overrides only valid local IDs, then restores the lower sound when disabled', () => {
  const layer = (id: string, hz: number) => ({
    owner: 'test',
    raw: JSON.stringify({ format: 1, events: { place: id }, sounds: { 'test:sound:a': hz } }),
  })
  const first = layer('test:sound:a', 1000)
  expect(sounds([first, layer('test:sound:a', 2000)]).place).toBe(2000)
  expect(
    sounds([
      first,
      layer('test:sound:missing', 2000),
      layer('other:sound:a', 900),
      layer('test:sound:a', 9000),
    ]),
  ).toEqual({ ...sounds([]), place: 1000 })
  expect(sounds([first]).place).toBe(1000)
})
