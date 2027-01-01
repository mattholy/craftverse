// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import BlockPanel, { type BlockPanelView } from './BlockPanel.vue'
import { i18n, selectLocale } from './i18n'
import type { Recipe } from './ui/host'

const root = document.documentElement
const originalLocale = i18n.global.locale.value
afterEach(() => {
  i18n.global.locale.value = originalLocale
  delete root.dataset.localPack
  for (const key of ['storage', 'crafting', 'processing', 'progress']) {
    root.style.removeProperty('--pack-panel_' + key)
  }
  root.style.removeProperty('--pack-recipe_sheet')
  root.style.removeProperty('--pack-recipe_button')
  vi.useRealTimers()
})
function view(kind: BlockPanelView['kind'], slots: number, capacity = 36): BlockPanelView {
  return {
    kind,
    block: 'shore:block:press',
    slots: Array(slots).fill(null),
    output: null,
    backpack: Array(capacity).fill(null),
    progress: 0,
  }
}
const appearance = { icons: {}, ui: { name: () => 'Shale' } }
const group = (id: string) => '[data-panel-group="' + id + '"]'

it('keeps storage and hotbar order, displays read-only stacks and focuses the only control', async () => {
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_storage', 'url(sheet.png)')
  i18n.global.locale.value = 'en-US'
  const storage = view('storage', 27)
  storage.backpack[0] = { item: 'shore:item:stone', count: 4 }
  storage.backpack[9] = { item: 'shore:item:tool', count: 1, durability: 6 }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ...appearance, view: storage },
  })
  try {
    expect(panel.classes()).toContain('sheet')
    expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(27)
    expect(panel.get(group('bag')).findAll('.slot')).toHaveLength(27)
    expect(panel.get(group('bar')).findAll('.slot')).toHaveLength(9)
    expect(panel.get(group('bar')).get('.slot').attributes('title')).toBe('Shale × 4')
    expect(panel.get(group('bag')).get('em').text()).toBe('6')
    expect(panel.text()).toContain('Read only')
    expect(panel.findAll('button')).toHaveLength(1)
    const close = panel.get('button')
    await panel.vm.$nextTick()
    expect(document.activeElement).toBe(close.element)
    expect(close.attributes('aria-label')).toBe('Close')
    i18n.global.locale.value = selectLocale(['fr-FR'])
    await panel.vm.$nextTick()
    expect(panel.text()).toContain('只读')
    expect(close.attributes('aria-label')).toBe('关闭')
    await close.trigger('click')
    expect(panel.emitted('close')).toHaveLength(1)
  } finally {
    panel.unmount()
  }
})

it('keeps the machine sheet when a single progress sprite is missing', async () => {
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_processing', 'url(sheet.png)')
  const machine = view('processing', 2)
  const panel = mount(BlockPanel, { props: { ...appearance, view: { ...machine, progress: 35 } } })
  expect(panel.classes()).toContain('sheet')
  expect(panel.get('[role="progressbar"]').attributes('aria-valuenow')).toBe('35')
  expect(panel.get('.arrow i').classes()).not.toContain('sprite')
  root.style.setProperty('--pack-panel_progress', 'url(progress.png)')
  await panel.setProps({ view: { ...machine, progress: 54 } })
  expect(panel.get('.arrow i').classes()).toContain('sprite')
  await panel.setProps({ view: view('crafting', 9) })
  expect(panel.classes()).not.toContain('sheet')
  expect(panel.findAll('button')).toHaveLength(1)
  expect(panel.find('#panel-readonly').exists()).toBe(true)
  expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(9)
  expect(panel.get(group('output')).findAll('.slot')).toHaveLength(1)
  panel.unmount()
})

const clay = 'shore:item:clay'
const sand = 'shore:item:sand'
const brick = 'shore:item:brick'
const recipe: Recipe = {
  id: 'shore:recipe:brick',
  category: 'building',
  output: { item: brick, count: 4 },
  inputs: Array.from({ length: 9 }, (_, i) => (i === 4 ? null : { items: [clay, sand], count: 1 })),
  available: true,
}
const ui = { name: (item: string) => (item === brick ? 'Brick' : item === clay ? 'Clay' : 'Sand') }

it('requests a preview first and takes one batch only on output activation', async () => {
  i18n.global.locale.value = 'en-US'
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_crafting', 'url(crafting.png)')
  root.style.setProperty('--pack-recipe_sheet', 'url(book.png)')
  root.style.setProperty('--pack-recipe_button', 'url(button.png)')
  const table = view('crafting', 9)
  table.backpack[0] = { item: sand, count: 8 }
  const preview = {
    slots: recipe.inputs.map((input) => input && { item: sand, count: input.count }),
    output: recipe.output,
  }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: {
      ui,
      icons: { [brick]: 'url(brick.png)' },
      view: table,
      recipes: [recipe],
      onChoose(chosen: Recipe) {
        void panel.setProps({ chosen, preview })
      },
    },
  })
  try {
    await panel.vm.$nextTick()
    const toggle = panel.get('button.recipe-toggle')
    expect(document.activeElement).toBe(toggle.element)
    expect(toggle.classes()).toContain('sprite')
    expect(panel.find('#panel-readonly').exists()).toBe(false)
    const output = panel.get('.output button')
    expect(output.attributes('disabled')).toBeDefined()
    await toggle.trigger('click')
    expect(panel.get('.recipe-book').classes()).not.toContain('plain')
    const result = panel.get('.results button')
    expect(result.get('span').attributes('style')).toContain('brick.png')
    await result.trigger('click')
    await panel.vm.$nextTick()
    expect(panel.emitted('choose')).toEqual([[recipe]])
    expect(panel.emitted('craft')).toBeUndefined()
    expect(panel.findAll('.workspace abbr')).toHaveLength(8)
    expect(panel.get('.workspace abbr').text()).toBe('Sand')
    expect(panel.get('.workspace .slot').attributes('title')).toBe('Sand × 1')
    expect(panel.get('.bar .slot').attributes('title')).toBe('Sand × 8')
    expect(table.slots.every((stack) => !stack)).toBe(true)
    expect(output.attributes('aria-label')).toBe('Craft Brick × 4')
    expect(output.attributes('disabled')).toBeUndefined()
    expect(document.activeElement).toBe(output.element)
    await output.trigger('click')
    expect(panel.emitted('craft')).toHaveLength(1)
    const exhausted = { ...recipe, available: false }
    await panel.setProps({ recipes: [exhausted], chosen: exhausted, preview: undefined })
    await panel.vm.$nextTick()
    expect(document.activeElement).toBe(result.element)
    expect(output.attributes('disabled')).toBeDefined()
    await output.trigger('click')
    expect(panel.emitted('craft')).toHaveLength(1)
  } finally {
    panel.unmount()
  }
})

it('shows the 3×3 ghost and localized text without a pack or ingredients', async () => {
  vi.useFakeTimers()
  i18n.global.locale.value = 'zh-CN'
  const missing = { ...recipe, available: false }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: view('crafting', 9), recipes: [missing] },
  })
  try {
    const toggle = panel.get('button.recipe-toggle')
    expect(toggle.text()).toBe('配方书')
    await toggle.trigger('click')
    expect(panel.get('.recipe-book').classes()).toContain('plain')
    const search = panel.get('input')
    await search.setValue('other')
    expect(panel.find('.results button').exists()).toBe(false)
    await search.setValue('brick')
    const result = panel.get('.results button')
    expect(result.text()).toBe('Brick')
    await result.trigger('click')
    expect(panel.emitted('choose')).toEqual([[missing]])
    await panel.setProps({ chosen: missing })
    const slots = panel.findAll('.workspace .slot')
    expect(slots).toHaveLength(9)
    expect(slots[4]!.attributes('title')).toBe('空格')
    expect(panel.findAll('.workspace .ghost')).toHaveLength(8)
    expect(panel.get('.output .ghost b').text()).toBe('4')
    expect(panel.get('[role="status"]').text()).toBe('材料或空间不足')
    const output = panel.get('.output button')
    expect(output.attributes('disabled')).toBeDefined()
    await output.trigger('click')
    expect(panel.emitted('craft')).toBeUndefined()
    ;(result.element as HTMLButtonElement).focus()
    await result.trigger('keydown', { key: 'Tab' })
    expect(document.activeElement).toBe(panel.get('header button').element)
    await toggle.trigger('click')
    expect(slots[0]!.attributes('title')).toBe('Clay × 1')
    await vi.advanceTimersByTimeAsync(1000)
    expect(slots[0]!.attributes('title')).toBe('Sand × 1')
    i18n.global.locale.value = 'en-US'
    await panel.setProps({ rejected: true })
    expect(panel.get('[role="status"]').text()).toBe('Couldn’t craft this item')
    expect(output.attributes('disabled')).toBeDefined()
  } finally {
    panel.unmount()
  }
})

it('keeps nonstandard capacities visible without drawing unbound slots', async () => {
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_storage', 'url(sheet.png)')
  const panel = mount(BlockPanel, { props: { ...appearance, view: view('storage', 54, 6) } })
  expect(panel.classes()).not.toContain('sheet')
  expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(54)
  expect(panel.get(group('workspace')).attributes('tabindex')).toBe('0')
  expect(panel.get(group('bar')).findAll('.slot')).toHaveLength(6)
  expect(panel.find(group('bag')).exists()).toBe(false)
  for (const capacity of [1, 3, 4]) {
    await panel.setProps({ view: view('processing', capacity, 50) })
    expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(capacity)
    expect(panel.get(group('bag')).findAll('.slot')).toHaveLength(41)
  }
  panel.unmount()
})
