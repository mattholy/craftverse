import { expect, test } from 'vitest'
import { detectPad, layouts } from './padIcons'
import { defaults, padFamilies, valid, type Settings } from './settings'

test.each([
  ['Wireless Controller (STANDARD GAMEPAD Vendor: 054c Product: 09cc)', 'playstation'],
  ['USB\\VID_054C&PID_0CE6', 'playstation'],
  ['DualSense Wireless Controller', 'playstation'],
  ['DualShock 4', 'playstation'],
  ['057e-2009-Pro Controller', 'switch'],
  ['Switch Pro Controller', 'switch'],
  ['Joy-Con (L+R)', 'switch'],
  ['Xbox Wireless Controller', 'xbox'],
  ['XInput STANDARD GAMEPAD', 'xbox'],
  ['Gamepad (Vendor: 045e Product: 028e)', 'xbox'],
  ['Wireless Controller', undefined],
  ['', undefined],
])('identifies the layout for %s', (id, expected) => {
  expect(detectPad(id)).toBe(expected)
})

test('only supported controller styles can be stored and cover all standard bindings', () => {
  expect(defaults.padStyle).toBe('auto')
  for (const padStyle of padFamilies) {
    expect(valid({ ...defaults, padStyle })).toBe(true)
    expect(new Set(layouts[padStyle]).size).toBe(16)
  }
  expect(valid({ ...defaults, padStyle: 'other' as Settings['padStyle'] })).toBe(false)
})
