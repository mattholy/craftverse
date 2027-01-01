// @vitest-environment jsdom
import { defaults, valid, padDefaults, physicalButton } from './settings'
import { expect, it } from 'vitest'
import { bindControls, Controls } from './controls'

function pad(axes: number[], ...pressed: number[]) {
  return {
    mapping: 'standard' as const,
    connected: true,
    index: 0,
    axes,
    buttons: Array.from({ length: 16 }, (_, i) => ({
      pressed: pressed.includes(i),
      touched: false,
      value: 0,
    })),
  }
}
const neutral = { movement: [0, 0], look: [0, 0], dig: false, place: false }

it('maps desktop and standard gamepad controls to equivalent tick samples', () => {
  const controls = new Controls()
  const dispose = bindControls(window, controls)
  window.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyW' }))
  window.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyA' }))
  window.dispatchEvent(new MouseEvent('mousedown', { button: 0 }))
  controls.mouse(12, -25)
  controls.mouse(38, -25)
  const desktop = controls.sample(pad([0.08, 0, 0, 0]))
  expect(desktop).toEqual({ ...neutral, movement: [-100, 100], look: [50, -50], dig: true })
  expect(controls.sample().look).toEqual([0, 0])
  expect(controls.sample(pad([-1, -1, 0.5, -0.5], 7))).toEqual(desktop)
  expect(controls.source).toBe('gamepad')
  expect(controls.sample(null)).toEqual(neutral)
  window.dispatchEvent(new MouseEvent('mousedown', { button: 2 }))
  expect(controls.sample().place).toBe(true)
  window.dispatchEvent(new Event('blur'))
  expect(controls.sample()).toEqual(neutral)
  dispose()
  window.dispatchEvent(new KeyboardEvent('keydown', { code: 'KeyD' }))
  expect(controls.sample()).toEqual(neutral)
})

it('ignores held triggers until release after switching and clears disconnected pads', () => {
  const controls = new Controls()
  const held = pad([1, 1, 0, 0], 6)
  expect(controls.sample(held).place).toBe(true)
  controls.key('KeyD', true)
  expect(controls.sample(held)).toEqual({ ...neutral, movement: [100, 0] })
  expect(controls.source).toBe('desktop')
  controls.sample(pad([]))
  expect(controls.sample(held).movement).toEqual([100, -100])
  expect(controls.sample({ ...held, connected: false })).toEqual(neutral)
  expect(controls.sample()).toEqual(neutral)
})

it('allows a new gamepad action after a neutral poll and desktop input', () => {
  const controls = new Controls()
  controls.sample(pad([], 7))
  controls.sample(pad([]))
  controls.key('KeyS', true)
  expect(controls.sample(pad([])).movement).toEqual([0, -100])
  expect(controls.sample(pad([], 6))).toEqual({ ...neutral, place: true })
  controls.reset()
  expect(controls.sample(pad([], 6))).toEqual(neutral)
})

it('uses saved bindings, axis response and requires neutral on resume', () => {
  const controls = new Controls({
    ...defaults,
    forward: 'KeyI',
    sensitivity: 200,
    deadzone: 25,
    curve: 2,
    swap: true,
    invert: true,
  })
  controls.key('KeyW', true)
  expect(controls.sample()).toEqual(neutral)
  controls.key('KeyI', true)
  expect(controls.sample().movement).toEqual([0, 100])
  const held = pad([0.2, -0.5, 0.5, -0.5], 6)
  expect(controls.sample(held)).toEqual({
    ...neutral,
    movement: [0, 25],
    look: [50, 50],
    dig: true,
  })
  controls.suspend()
  expect(controls.sample(held)).toEqual(neutral)
  controls.sample(pad([]))
  expect(controls.sample(held).dig).toBe(true)
})
it('cycles only on fresh bumper presses, including after pause', () => {
  const c = new Controls()
  c.sample(pad([], 4))
  c.sample(pad([], 4))
  expect(c.cycle).toBe(-1)
  c.suspend()
  c.sample(pad([], 5))
  expect(c.cycle).toBe(0)
  c.sample(pad([]))
  c.sample(pad([], 5))
  expect(c.cycle).toBe(1)
})

it('requires two separate jump presses within 300ms and forgets taps on pause', () => {
  const c = new Controls({ ...defaults, jump: 'KeyI' })
  for (const code of ['KeyF', 'Home', 'Space']) {
    c.key(code, true, 0)
    c.key(code, false, 1)
    c.key(code, true, 100)
    expect(c.takeFlight()).toBe(false)
  }
  c.key('KeyI', true, 100)
  c.key('KeyI', true, 110)
  expect(c.rise).toBe(true)
  expect(c.takeFlight()).toBe(false)
  c.key('KeyI', false, 120)
  c.key('KeyI', true, 420)
  expect(c.takeFlight()).toBe(false)
  c.reset()
  c.key('KeyI', true, 450)
  expect(c.takeFlight()).toBe(false)
  c.key('KeyI', false, 460)
  c.key('KeyI', true, 550)
  expect(c.takeFlight()).toBe(true)
  expect(c.takeFlight()).toBe(false)
})

it('keeps both modifier sides independent, honors remaps and clears gait on suspend', () => {
  const c = new Controls()
  c.key('ShiftLeft', true)
  c.key('ShiftRight', true)
  c.key('ShiftLeft', false)
  expect(c.buttons(false)).toBe(8)
  c.key('ControlRight', true)
  c.key('Space', true)
  expect(c.buttons(true)).toBe(15)
  c.suspend()
  expect(c.buttons(false)).toBe(0)
  const custom = new Controls({ ...defaults, crouch: 'KeyC', sprint: 'Control' })
  custom.key('ControlLeft', true)
  expect(custom.buttons(false)).toBe(8)
  custom.key('KeyC', true)
  expect(custom.buttons(false)).toBe(10)
})

it('toggles sprint, crouch and crawl on separate edges, not every frame', () => {
  const c = new Controls()
  c.sample(pad([], 10))
  c.sample(pad([], 10))
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(8)
  c.sample(pad([], 10))
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 1))
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(2)
  c.sample(pad([], 1))
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 11))
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(16)
  c.sample(pad([], 1))
  expect(c.buttons(false)).toBe(2)
  c.sample(pad([], 1), true)
  expect(c.buttons(false)).toBe(2)
  c.sample(pad([]), true)
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 10))
  c.suspend()
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 10))
  expect(c.buttons(false)).toBe(0)
  c.key('KeyZ', true)
  c.key('KeyZ', false)
  expect(c.buttons(false)).toBe(16)
  c.suspend()
  c.sample(pad([]))
  c.sample(pad([], 12))
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(16)
  c.key('KeyZ', true)
  expect(c.buttons(false)).toBe(0)
})

it('retains short gamepad taps until the next physics step, once only', () => {
  const c = new Controls()
  c.sample(pad([], 0))
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(1)
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 1), true)
  c.sample(pad([]), true)
  expect(c.buttons(false)).toBe(2)
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([], 0))
  c.suspend()
  expect(c.buttons(false)).toBe(0)
})

it('requires two jump edges within 300 ms on the same controller to toggle flight', () => {
  const c = new Controls()
  const tap = (time: number) => {
    c.sample(pad([], 0), false, time)
    c.sample(pad([]), false, time + 1)
  }
  tap(10)
  tap(311)
  expect(c.takeFlight()).toBe(false)
  tap(611)
  expect(c.takeFlight()).toBe(true)
  expect(c.takeFlight()).toBe(false)
  tap(700)
  c.sample(null)
  tap(750)
  expect(c.takeFlight()).toBe(false)
  c.suspend()
  c.sample(pad([]))
  tap(800)
  expect(c.takeFlight()).toBe(false)
})

it('uses physical game bindings independently of menu confirm, including shortcut edges', () => {
  const s = {
    ...defaults,
    confirm: 1,
    swap: true,
    padBindings: {
      ...padDefaults,
      jump: 12,
      perspective: 0,
      inventory: 14,
      emote: 3,
      previous: 15,
      chat: 4,
      next: 8,
      place: 7,
      dig: 6,
    },
  }
  expect(valid(s)).toBe(true)
  const c = new Controls(s)
  expect(physicalButton(s, s.padBindings.perspective)).toBe(0)
  expect(physicalButton(s, s.padBindings.place)).toBe(6)
  c.sample(pad([], 12, 10, 14, 15, 0))
  expect(c.buttons(false)).toBe(9)
  expect(c.inventory).toBe(true)
  expect(c.cycle).toBe(-1)
  expect(c.shortcut).toBe('perspective')
  c.inventory = false
  c.sample(pad([], 14, 15, 0))
  expect(c.shortcut).toBeUndefined()
  expect(c.inventory).toBe(false)
  expect(c.cycle).toBe(-1)
  expect(c.sample(pad([], 7, 8, 1)).dig).toBe(true)
  expect(c.cycle).toBe(0)
  expect(c.buttons(false)).toBe(2)
  expect(c.sample(pad([], 6, 10)).place).toBe(true)
  c.key('KeyW', true)
  expect(c.buttons(false)).toBe(0)
  c.sample(pad([]))
  expect(c.buttons(false)).toBe(0)
})

it('rejects duplicate, reserved, malformed and active extension button conflicts', () => {
  for (const jump of [1, 9, 16, -1, 2, 2.5])
    expect(valid({ ...defaults, padBindings: { ...padDefaults, jump } })).toBe(false)
  const s = { ...defaults, bindings: { bag: { pad: '11', key: '' } } }
  expect(valid(s)).toBe(true)
  expect(valid(s, ['bag'])).toBe(false)
})
