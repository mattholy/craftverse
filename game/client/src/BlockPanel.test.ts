// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it } from 'vitest'
import BlockPanel, { type BlockPanelView } from './BlockPanel.vue'
import { i18n, selectLocale } from './i18n'

const root = document.documentElement
const originalLocale = i18n.global.locale.value
afterEach(() => {
  i18n.global.locale.value = originalLocale
  delete root.dataset.localPack
  for (const key of ['storage', 'crafting', 'processing', 'progress']) {
    root.style.removeProperty('--pack-panel_' + key)
  }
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
  expect(panel.get(group('workspace')).findAll('.slot')).toHaveLength(9)
  expect(panel.get(group('output')).findAll('.slot')).toHaveLength(1)
  panel.unmount()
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
