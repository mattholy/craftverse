import { expect, test } from 'vitest'
import { availableName, validSeed, worldSeed } from './world-input'

test('seed input preserves uint64s and hashes other text as UTF-8', () => {
  expect(worldSeed('000')).toBe('0')
  expect(worldSeed('18446744073709551615')).toBe('18446744073709551615')
  expect(worldSeed('hello')).toBe('11831194018420276491')
  expect(worldSeed('hello ')).not.toBe(worldSeed('hello'))
  expect(worldSeed('山🌲')).toBe('11378741153131344937')
  for (const text of ['', '18446744073709551616', '🌲'.repeat(127), '-1', ' '])
    expect(validSeed(worldSeed(text)!)).toBe(true)
  expect(worldSeed('山'.repeat(128))).toBeUndefined()
  expect(worldSeed('🌲'.repeat(128))).toBeUndefined()
  expect(validSeed('18446744073709551616')).toBe(false)
  expect(validSeed('hello')).toBe(false)
})

test('new worlds use the first free normalized name within the manifest limit', () => {
  const list = ['West', 'Ｗest-2', 'West-4'].map((name) => ({ name }))
  expect(availableName('west', list)).toBe('west-3')
  expect(availableName('East', list)).toBe('East')
  const name = 'a'.repeat(45) + '🌲b'
  expect(availableName(name, [{ name }])).toBe('a'.repeat(45) + '-2')
})
