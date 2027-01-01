// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { profiles } from 'virtual:cv-games'
import BlockPanel, { type BlockPanelView } from './BlockPanel.vue'
import { loadProfile, packageView } from './games'
import { i18n, selectLocale } from './i18n'
import type { Recipe } from './ui/host'

const root = document.documentElement
const originalLocale = i18n.global.locale.value
afterEach(() => {
  i18n.global.locale.value = originalLocale
  delete root.dataset.localPack
  for (const key of ['storage', 'crafting', 'processing', 'progress', 'flame']) {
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

it('shows the localized pickaxe and its durability with or without a sprite', async () => {
  const ui = packageView(await loadProfile(profiles.default!))
  const table = view('crafting', 9)
  const item = 'craftverse:item:wooden_pickaxe'
  table.output = { item, count: 1, durability: 59 }
  i18n.global.locale.value = selectLocale(['fr-FR'])
  const panel = mount(BlockPanel, { props: { ui, view: table, icons: {}, recipes: [] } })
  try {
    const result = panel.get(group('output'))
    expect(result.get('abbr').text()).toBe('木镐')
    expect(result.get('em').text()).toBe('59')
    expect(result.get('button').attributes('aria-label')).toBe('合成 木镐 × 1，耐久 59')
    i18n.global.locale.value = 'en-US'
    await panel.setProps({ icons: { [item]: 'url(tool.png)' } })
    expect(result.find('abbr').exists()).toBe(false)
    expect(result.get('i').attributes('style')).toContain('tool.png')
    expect(result.get('button').attributes('aria-label')).toBe(
      'Craft Wooden Pickaxe × 1, durability 59',
    )
  } finally {
    panel.unmount()
  }
})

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

it('displays live heat independently of progress, pack availability and write access', async () => {
  i18n.global.locale.value = 'en-US'
  const machine = { ...view('processing', 2), revision: 4, fuel: 0 }
  const panel = mount(BlockPanel, { props: { ui, icons: {}, view: machine } })
  try {
    expect(panel.classes()).not.toContain('sheet')
    expect(panel.classes()).toContain('inventory')
    expect(panel.findAll('button.slot')).toHaveLength(39)
    expect(panel.find('.recipe-toggle').exists()).toBe(false)
    const heat = panel.get('[role="meter"]')
    const progress = panel.get('[role="progressbar"]')
    expect(heat.attributes('aria-label')).toBe('Fuel')
    expect(heat.attributes('aria-valuenow')).toBe('0')
    expect(heat.get('i').classes()).not.toContain('sprite')
    expect(progress.attributes('aria-label')).toBe('Processing 0%')
    expect(panel.get('.workspace button').attributes('aria-label')).toBe('Input slot 1, Empty')
    root.dataset.localPack = ''
    root.style.setProperty('--pack-panel_processing', 'url(machine.png)')
    root.style.setProperty('--pack-panel_flame', 'url(flame.png)')
    i18n.global.locale.value = selectLocale(['fr-FR'])
    await panel.setProps({ view: { ...machine, fuel: 83, progress: 24 } })
    expect(panel.classes()).toContain('sheet')
    expect(heat.attributes('aria-label')).toBe('燃料')
    expect(heat.attributes('aria-valuenow')).toBe('83')
    expect(heat.attributes('style')).toContain('--fuel: 83%')
    expect(heat.get('i').classes()).toContain('sprite')
    expect(progress.get('i').classes()).not.toContain('sprite')
    expect(progress.attributes('aria-label')).toBe('加工进度 24%')
    expect(panel.get('.workspace button:last-child').attributes('aria-label')).toContain('燃料')
    await panel.setProps({ view: { ...machine, revision: null, fuel: 79 } })
    expect(panel.find('button.slot').exists()).toBe(false)
    expect(heat.attributes('aria-valuenow')).toBe('79')
    await panel.setProps({ view: { ...machine, fuel: null } })
    expect(panel.find('button.slot, .heat').exists()).toBe(false)
    expect(panel.get('#panel-readonly').text()).toBe('只读')
  } finally {
    panel.unmount()
  }
})

it('moves directly between either processing slot and the offset output', async () => {
  const machine = { ...view('processing', 2), revision: 4, fuel: 72 }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: machine },
  })
  try {
    await panel.vm.$nextTick()
    const output = panel.get('.output button.slot')
    for (const input of panel.findAll('.workspace button.slot')) {
      ;(input.element as HTMLButtonElement).focus()
      await input.trigger('keydown', { code: 'ArrowRight' })
      expect(document.activeElement).toBe(output.element)
      await output.trigger('keydown', { code: 'ArrowLeft' })
      expect(document.activeElement).toBe(input.element)
    }
  } finally {
    panel.unmount()
  }
})

it('allows taking processed items and excludes output from placement previews and drag batches', async () => {
  const machine = { ...view('processing', 2), revision: 4, fuel: 72, output: recipe.output }
  const panel = mount(BlockPanel, { props: { ui, icons: {}, view: machine } })
  try {
    const output = panel.get('.output button.slot')
    const input = panel.get('.workspace button')
    const fuel = panel.get('.workspace button:last-child')
    await input.trigger('mousedown', { button: 0 })
    await fuel.trigger('mousedown', { button: 2 })
    // The controller issues synthetic click/contextmenu without mouse down.
    await output.trigger('click')
    await output.trigger('contextmenu')
    await output.trigger('click', { shiftKey: true })
    await output.trigger('keydown', { code: 'Digit9' })
    const held = { ...machine, cursor: { item: brick, count: 4 }, cursorLimit: 64 }
    await panel.setProps({ view: held })
    await output.trigger('mousedown', { button: 2 })
    await fuel.trigger('mouseenter')
    window.dispatchEvent(new MouseEvent('mouseup', { button: 2 }))
    await input.trigger('mousedown', { button: 0 })
    await output.trigger('mouseenter')
    await panel.get('.bar button').trigger('mouseenter')
    await panel.setProps({ view: { ...held, fuel: 65, progress: 42 } })
    expect(panel.findAll('.marked')).toHaveLength(2)
    expect(output.classes()).not.toContain('marked')
    expect(output.attributes('title')).toBe('Brick × 4')
    window.dispatchEvent(new MouseEvent('mouseup'))
    expect(panel.emitted('operate')).toEqual([
      [{ click: { slot: ['grid', 0], right: false } }],
      [{ click: { slot: ['grid', 1], right: true } }],
      [{ click: { slot: ['output', 0], right: false } }],
      [{ click: { slot: ['output', 0], right: true } }],
      [{ quick: ['output', 0] }],
      [{ hotbar: { from: ['output', 0], index: 8 } }],
      [{ click: { slot: ['output', 0], right: true } }],
      [
        {
          spread: {
            slots: [
              ['grid', 0],
              ['backpack', 0],
            ],
            right: false,
          },
        },
      ],
    ])
  } finally {
    panel.unmount()
  }
})

it('uses the storage sheet and sends workspace, backpack and hotbar gestures without recipes', async () => {
  i18n.global.locale.value = 'en-US'
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_storage', 'url(storage.png)')
  const storage = view('storage', 27)
  storage.revision = 4
  storage.slots[26] = { item: clay, count: 8 }
  storage.backpack[9] = { item: sand, count: 2 }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: storage },
  })
  try {
    await panel.vm.$nextTick()
    expect(panel.classes()).toEqual(expect.arrayContaining(['sheet', 'inventory']))
    expect(panel.find('#panel-readonly, .recipe-toggle, .output').exists()).toBe(false)
    expect(panel.findAll('button.slot')).toHaveLength(63)
    expect(document.activeElement).toBe(panel.get('.workspace button').element)
    const last = panel.get('.workspace button:last-child')
    expect(last.attributes('aria-label')).toBe('Storage slot 27, Clay × 8')
    await last.trigger('mousedown', { button: 2 })
    await last.trigger('keydown', { code: 'Digit8' })
    await panel.get('.bag button').trigger('mousedown', { button: 0, shiftKey: true })
    await panel.get('.bar button').trigger('keydown', { code: 'Space' })
    await last.trigger('click', { shiftKey: true })
    expect(panel.emitted('operate')).toEqual([
      [{ click: { slot: ['grid', 26], right: true } }],
      [{ hotbar: { from: ['grid', 26], index: 7 } }],
      [{ quick: ['backpack', 9] }],
      [{ click: { slot: ['backpack', 0], right: true } }],
      [{ quick: ['grid', 26] }],
    ])
    expect(storage.slots[26]?.count).toBe(8)
    i18n.global.locale.value = selectLocale(['fr-FR'])
    await panel.setProps({ rejected: true })
    expect(last.attributes('aria-label')).toBe('储物第 27 格，Clay × 8')
    expect(panel.get('[role="status"]').text()).toBe('操作未完成，物品已保留')
  } finally {
    panel.unmount()
  }
})

it('cancels a storage drag when the host refreshes contents or revokes access', async () => {
  const storage = view('storage', 5, 6)
  storage.revision = 1
  storage.cursor = { item: sand, count: 6 }
  storage.cursorLimit = 8
  const panel = mount(BlockPanel, { props: { ui, icons: {}, view: storage } })
  try {
    expect(panel.findAll('button.slot')).toHaveLength(11)
    expect(panel.find('.table-cursor').exists()).toBe(true)
    const last = panel.get('.workspace button:last-child')
    const bar = panel.get('.bar button')
    for (const revision of [2, null]) {
      await last.trigger('mousedown', { button: 0 })
      await bar.trigger('mouseenter')
      expect(panel.findAll('.marked')).toHaveLength(2)
      await panel.setProps({ view: { ...storage, revision } })
      window.dispatchEvent(new MouseEvent('mouseup'))
      expect(panel.find('.marked').exists()).toBe(false)
      expect(panel.emitted('operate')).toBeUndefined()
    }
    expect(panel.find('button.slot, .table-cursor').exists()).toBe(false)
    expect(panel.attributes('aria-describedby')).toBe('panel-readonly')
    expect(panel.classes()).not.toContain('inventory')
    await panel.setProps({ view: { ...view('processing', 2), revision: 5 } })
    expect(panel.find('button.slot').exists()).toBe(false)
  } finally {
    panel.unmount()
  }
})

it('uses only the filled grid from the host and asks for one or all batches', async () => {
  i18n.global.locale.value = 'en-US'
  root.dataset.localPack = ''
  root.style.setProperty('--pack-panel_crafting', 'url(crafting.png)')
  root.style.setProperty('--pack-recipe_sheet', 'url(book.png)')
  root.style.setProperty('--pack-recipe_button', 'url(button.png)')
  const table = view('crafting', 9)
  table.backpack[0] = { item: sand, count: 8 }
  const filled = {
    ...table,
    backpack: Array(36).fill(null),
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
        void panel.setProps({ chosen, view: filled })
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
    expect(panel.emitted('operate')).toBeUndefined()
    expect(panel.findAll('.workspace abbr')).toHaveLength(8)
    expect(panel.get('.workspace abbr').text()).toBe('Sand')
    expect(panel.get('.workspace .slot').attributes('title')).toBe('Sand × 1')
    expect(panel.get('.bar .slot').attributes('title')).toBe('Empty')
    expect(table.slots.every((stack) => !stack)).toBe(true)
    expect(output.attributes('aria-label')).toBe('Craft Brick × 4')
    expect(output.attributes('disabled')).toBeUndefined()
    expect(document.activeElement).toBe(output.element)
    await output.trigger('click')
    await output.trigger('click', { shiftKey: true })
    expect(panel.emitted('operate')).toEqual([['craft'], ['craft_all']])
    const exhausted = { ...recipe, available: false }
    await panel.setProps({ recipes: [exhausted], chosen: exhausted, view: view('crafting', 9) })
    await panel.vm.$nextTick()
    expect(document.activeElement).toBe(result.element)
    expect(output.attributes('disabled')).toBeDefined()
    await output.trigger('click')
    expect(panel.emitted('operate')).toHaveLength(2)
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
    expect(panel.emitted('operate')).toBeUndefined()
    ;(result.element as HTMLButtonElement).focus()
    await result.trigger('keydown', { key: 'Tab' })
    expect(document.activeElement).toBe(panel.get('.workspace .slot').element)
    await toggle.trigger('click')
    expect(slots[0]!.attributes('title')).toBe('Clay × 1')
    await vi.advanceTimersByTimeAsync(1000)
    expect(slots[0]!.attributes('title')).toBe('Sand × 1')
    i18n.global.locale.value = 'en-US'
    await panel.setProps({ rejected: true })
    expect(panel.get('[role="status"]').text()).toBe('No items were moved')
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
  await panel.setProps({ view: view('storage', 54) })
  expect(panel.classes()).toContain('six-rows')
  expect(panel.classes()).toContain('sheet')
  expect(panel.get(group('workspace')).classes()).not.toContain('scroll')
  for (const capacity of [1, 3, 4]) {
    await panel.setProps({ view: view('processing', capacity, 50) })
    expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(capacity)
    expect(panel.get(group('bag')).findAll('.slot')).toHaveLength(41)
  }
  panel.unmount()
})

it('sends only authorized addresses, including the physical bag offset, to the host', async () => {
  const table = view('crafting', 9)
  table.backpack[9] = { item: sand, count: 3 }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: table, recipes: [] },
  })
  try {
    const ninth = panel.get('.workspace button:last-child')
    const first = panel.get('.bar button')
    const tenth = panel.get('.bag button')
    expect(panel.findAll('button.slot')).toHaveLength(45)
    expect(ninth.attributes('data-slot')).toBe('["grid",8]')
    await tenth.trigger('mousedown', { button: 2 })
    await first.trigger('mousedown', { button: 0 })
    // Mouse press actions shouldn't be submitted twice on click.
    await first.trigger('click', { detail: 1 })
    await ninth.trigger('mousedown', { button: 0, shiftKey: true })
    await ninth.trigger('keydown', { code: 'Digit3' })
    await ninth.trigger('keydown', { code: 'Space' })
    await first.trigger('keydown', { code: 'Enter', shiftKey: true })
    // Synthetic pad actions take the keyboard path, without a pointer press.
    await ninth.trigger('click')
    await tenth.trigger('contextmenu')
    await panel.get('.recipe-toggle').trigger('click')
    await panel.get('input').trigger('keydown', { code: 'Digit6' })
    expect(panel.emitted('operate')).toEqual([
      [{ click: { slot: ['backpack', 9], right: true } }],
      [{ click: { slot: ['backpack', 0], right: false } }],
      [{ quick: ['grid', 8] }],
      [{ hotbar: { from: ['grid', 8], index: 2 } }],
      [{ click: { slot: ['grid', 8], right: true } }],
      [{ quick: ['backpack', 0] }],
      [{ click: { slot: ['grid', 8], right: false } }],
      [{ click: { slot: ['backpack', 9], right: true } }],
    ])
    expect(table.backpack[9]?.count).toBe(3)
    await panel.setProps({ recipes: undefined })
    expect(panel.findAll('button.slot')).toHaveLength(0)
    await panel.get('.workspace .slot').trigger('mousedown', { button: 2 })
    expect(panel.emitted('operate')).toHaveLength(8)
  } finally {
    panel.unmount()
  }
})

it('previews capped and single-item spreads without moving anything until release', async () => {
  i18n.global.locale.value = 'en-US'
  const table = view('crafting', 9)
  table.cursor = { item: sand, count: 7 }
  table.cursorLimit = 8
  table.slots[0] = { item: sand, count: 7 }
  table.slots[1] = { item: brick, count: 1 }
  table.slots[2] = { item: sand, count: 8 }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: table, recipes: [] },
  })
  try {
    const cells = panel.findAll('.workspace button')
    const cursor = panel.get('.table-cursor')
    expect(cursor.attributes('title')).toBe('Sand × 7')
    const bar = panel.get('.bar button')
    for (const button of [0, 2]) {
      await cells[0]!.trigger('mousedown', { button })
      for (const i of [1, 2, 0]) await cells[i]!.trigger('mouseenter')
      await bar.trigger('mouseenter')
      expect(panel.findAll('.marked')).toHaveLength(2)
      expect(cells[0]!.attributes('title')).toBe('Sand × 8')
      expect(bar.attributes('title')).toBe(button === 0 ? 'Sand × 3' : 'Sand × 1')
      expect(cursor.get('b').text()).toBe(button === 0 ? '3' : '5')
      expect(table.slots[0]?.count).toBe(7)
      expect(panel.emitted('operate')?.length ?? 0).toBe(button === 0 ? 0 : 1)
      window.dispatchEvent(new MouseEvent('mouseup', { button }))
      await panel.vm.$nextTick()
      expect(panel.findAll('.marked')).toHaveLength(0)
      expect(panel.emitted('operate')?.at(-1)).toEqual([
        {
          spread: {
            slots: [
              ['grid', 0],
              ['backpack', 0],
            ],
            right: button === 2,
          },
        },
      ])
    }
    await bar.trigger('mousedown', { button: 2 })
    window.dispatchEvent(new MouseEvent('mouseup', { button: 2 }))
    expect(panel.emitted('operate')?.at(-1)).toEqual([
      { click: { slot: ['backpack', 0], right: true } },
    ])
    await bar.trigger('mousedown', { button: 0, detail: 2 })
    expect(panel.emitted('operate')?.at(-1)).toEqual(['gather'])
  } finally {
    panel.unmount()
  }
})

it('cancels an unfinished drag on blur or a revision change and never hides a real stack under ghosts', async () => {
  i18n.global.locale.value = 'en-US'
  const table = view('crafting', 9)
  table.revision = 3
  table.cursor = { item: sand, count: 3 }
  table.cursorLimit = 8
  table.slots[8] = { item: clay, count: 1 }
  const missing = { ...recipe, available: false }
  const panel = mount(BlockPanel, {
    attachTo: document.body,
    props: { ui, icons: {}, view: table, recipes: [missing], chosen: missing },
  })
  try {
    const cells = panel.findAll('.workspace button')
    expect(cells[8]!.attributes('title')).toBe('Clay × 1')
    expect(panel.find('.ghost').exists()).toBe(false)
    expect(panel.get('[role="status"]').text()).toBe('Need materials or space')
    for (const cancel of ['blur', 'revision']) {
      await cells[0]!.trigger('mousedown', { button: 0 })
      await cells[1]!.trigger('mouseenter')
      expect(panel.findAll('.marked')).toHaveLength(2)
      if (cancel === 'blur') window.dispatchEvent(new Event('blur'))
      else await panel.setProps({ view: { ...table, revision: 4 } })
      window.dispatchEvent(new MouseEvent('mouseup'))
      await panel.vm.$nextTick()
      expect(panel.findAll('.marked')).toHaveLength(0)
      expect(panel.emitted('operate')).toBeUndefined()
    }
    await panel.setProps({ view: view('storage', 27) })
    expect(panel.findAll('button.slot')).toHaveLength(0)
    expect(panel.find('.recipe-toggle').exists()).toBe(false)
    expect(panel.find('.table-cursor').exists()).toBe(false)
  } finally {
    panel.unmount()
  }
})
