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

function gamepad() {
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
  return tick
}

it('keeps Back in the menu, skips unavailable bindings and repeats only navigation', () => {
  const tick = gamepad()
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

it('pages through read-only content and leaves it at either end', () => {
  const tick = gamepad()
  const wrapper = mount(
    {
      setup() {
        useGamepad(ref({ ...defaults }))
        return () =>
          h('dialog', { open: true }, [
            h('div', { class: 'dialog-content' }, [
              h('select'),
              h('section', { tabindex: 0, 'data-pad-scroll': '' }),
            ]),
            h('button', { 'data-back': '' }),
          ])
      },
    },
    { attachTo: document.body },
  )
  try {
    const area = wrapper.get('section').element
    const mode = wrapper.get('select').element
    const back = wrapper.get('button').element
    Object.defineProperty(area, 'clientHeight', { value: 200 })
    Object.defineProperty(area, 'scrollHeight', { value: 480, configurable: true })
    mode.focus()
    tick(0)
    tick(10, 13)
    expect(document.activeElement).toBe(area)
    tick(500, 13)
    expect(area.scrollTop).toBeGreaterThan(0)
    tick(650, 13)
    tick(800, 13)
    expect(document.activeElement).toBe(back)
    tick(900, 12)
    expect(document.activeElement).toBe(area)
    area.scrollTop = 0
    tick(1400, 12)
    expect(document.activeElement).toBe(mode)
    Object.defineProperty(area, 'scrollHeight', { value: 200 })
    tick(1500, 13)
    expect(document.activeElement).toBe(back)
  } finally {
    wrapper.unmount()
  }
})

it('moves between a selected row and long details without changing packages', () => {
  const tick = gamepad()
  const wrapper = mount(
    {
      setup() {
        useGamepad(ref({ ...defaults }))
        return () =>
          h('dialog', { open: true }, [
            h('div', { 'data-pad-panes': '' }, [
              h('button', { role: 'option', 'aria-selected': 'true' }),
              h('button', { role: 'option', 'aria-selected': 'false' }),
              h('article', { tabindex: 0, 'data-pad-scroll': '' }),
            ]),
          ])
      },
    },
    { attachTo: document.body },
  )
  try {
    const row = wrapper.get('button').element
    const details = wrapper.get('article').element
    Object.defineProperty(details, 'clientHeight', { value: 160 })
    Object.defineProperty(details, 'scrollHeight', { value: 900 })
    row.focus()
    tick(0)
    tick(10, 15)
    expect(document.activeElement).toBe(details)
    tick(20, 13)
    expect(details.scrollTop).toBeGreaterThan(0)
    tick(30, 14)
    expect(document.activeElement).toBe(row)
  } finally {
    wrapper.unmount()
  }
})
