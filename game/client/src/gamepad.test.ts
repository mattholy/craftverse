// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { h, ref } from 'vue'
import { useGamepad } from './gamepad'
import { moveInventoryFocus } from './inventoryFocus'
import { defaults } from './settings'

afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('follows inventory rows on screen even when the hotbar comes first in the DOM', () => {
  const grid = document.createElement('div')
  const slot = (x: number, y: number) => {
    const button = document.createElement('button')
    button.getBoundingClientRect = () => new DOMRect(x, y, 54, 54)
    grid.append(button)
    return button
  }
  const hotbar = slot(58, 120)
  slot(0, 0)
  const start = slot(58, 0)
  slot(0, 58)
  slot(58, 29).disabled = true
  const middle = slot(58, 58)
  const right = slot(116, 58)
  document.body.append(grid)
  try {
    moveInventoryFocus(grid, start, 'ArrowDown')
    expect(document.activeElement).toBe(middle)
    moveInventoryFocus(grid, middle, 'ArrowRight')
    expect(document.activeElement).toBe(right)
    moveInventoryFocus(grid, right, 'ArrowLeft')
    expect(document.activeElement).toBe(middle)
    moveInventoryFocus(grid, middle, 'ArrowDown')
    expect(document.activeElement).toBe(hotbar)
    moveInventoryFocus(grid, hotbar, 'ArrowUp')
    expect(document.activeElement).toBe(middle)
  } finally {
    grid.remove()
  }
})

it('keeps Back in the menu, skips unavailable bindings and repeats only navigation', () => {
  let frame: (time: number) => void
  const buttons = Array.from({ length: 16 }, () => ({ pressed: false }))
  vi.stubGlobal('requestAnimationFrame', (tick: typeof frame) => {
    frame = tick
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', vi.fn())
  vi.stubGlobal('navigator', {
    getGamepads: () => [{ connected: true, mapping: 'standard', index: 0, axes: [0, 0], buttons }],
  })
  vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  vi.spyOn(HTMLElement.prototype, 'getClientRects').mockReturnValue(
    Object.assign([new DOMRect()], { item: () => null }),
  )
  const tick = (time: number, ...keys: number[]) => {
    buttons.forEach((button, i) => (button.pressed = keys.includes(i)))
    frame(time)
  }
  const pause = vi.fn()
  const settings = ref({ ...defaults })
  const wrapper = mount(
    {
      setup() {
        useGamepad(settings)
        return () =>
          h('div', { class: 'session', 'data-paused': 'false', 'data-stage': 'playing' }, [
            h(
              'select',
              [0, 1, 2, 3].map((i) => h('option', { disabled: i === 1 }, i)),
            ),
          ])
      },
    },
    { attachTo: document.body },
  )
  window.addEventListener('cv-pause', pause)
  try {
    tick(0, 1)
    tick(30, 1)
    expect(pause).not.toHaveBeenCalled()
    tick(50, 1, 9)
    wrapper.element.setAttribute('data-paused', 'true')
    tick(500, 1, 9)
    expect(pause).toHaveBeenCalledTimes(1)
    settings.value.confirm = 1
    tick(530, 0)
    expect(pause).toHaveBeenCalledTimes(2)
    const select = wrapper.get('select').element
    select.focus()
    tick(560, 15)
    expect(select.selectedIndex).toBe(2)
    tick(600, 15)
    expect(select.selectedIndex).toBe(2)
    tick(970, 15)
    expect(select.selectedIndex).toBe(3)
    tick(990, 14)
    expect(select.selectedIndex).toBe(2)
  } finally {
    window.removeEventListener('cv-pause', pause)
    wrapper.unmount()
  }
})
