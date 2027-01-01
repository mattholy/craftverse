// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { it, expect, vi } from 'vitest'
import { profiles } from 'virtual:cv-games'
import { packageView, loadProfile } from '../games'
import { createUi, type View } from './host'
import UiPanel from './UiPanel.vue'

it('detaches the previous workshop before a queued button can send another command', async () => {
  const ui = createUi([], packageView(await loadProfile(profiles.p10!)), true)
  expect(ui.slotLabel(2)).toEqual(ui.slotLabel(0))
  expect(ui.slotLabel(1)).not.toEqual(ui.slotLabel(0))
  const [kiln] = ui.registry.list('container')
  const send = vi.fn()
  const detach = ui.attach({
    read: () =>
      ({
        items: { workshop: { kiln: { output: { item: 'craftverse:item:brick', count: 1 } } } },
        progress: 52,
      }) as View,
    describe: () => 'brick',
    send,
  })
  const panel = mount(UiPanel, { props: { panel: kiln! } })
  expect(panel.get('progress').attributes('value')).toBe('52')
  await panel.get('.collect').trigger('click')
  expect(send).toHaveBeenCalledWith('collect')
  detach()
  await panel.get('.collect').trigger('click')
  expect(send).toHaveBeenCalledTimes(1)
  expect(panel.get('.collect').attributes('disabled')).toBeDefined()
  panel.unmount()
})

it('renders package labels as text, including fallback, and never as HTML', async () => {
  const { localizedLabels } = await import('./labels')
  const { i18n } = await import('../i18n')
  const raw = '<img src="x"> {payload}'
  const labels = localizedLabels({ welcome: raw }, {})
  const ui = createUi([], packageView(await loadProfile(profiles.default!)))
  ui.registry.register(
    JSON.stringify({
      format: 1,
      panels: [
        {
          id: 'test:panel:demo',
          target: 'menu',
          title: 'welcome',
          children: [{ type: 'text', label: 'welcome' }],
        },
      ],
    }),
    { owner: 'test', targets: { menu: { labels } } },
  )
  const panel = mount(UiPanel, { props: { panel: ui.registry.list('menu')[0]! } })
  try {
    i18n.global.locale.value = 'en-US'
    await panel.vm.$nextTick()
    expect(panel.find('img').exists()).toBe(false)
    expect(panel.get('small').text()).toBe(raw)
    expect(() => localizedLabels({ bad: 'x'.repeat(257) }, {})).toThrow('cv:uiInvalid')
  } finally {
    i18n.global.locale.value = 'zh-CN'
    panel.unmount()
  }
})

it('lets independent roots define localized tabs and refuses malformed or add-on overrides', () => {
  const group = {
    label: 'stone',
    icon: 'coast:item:salt',
    items: ['coast:item:salt', 'coast:item:salt'],
  }
  const root = {
    manifest: '{"id":"coast"}',
    zh: '{"stone":"海盐"}',
    digest: 'coast',
    creative: JSON.stringify({ tabs: [group] }),
  }
  const profile = { root: 'coast', roots: { coast: '*' }, packages: [root] }
  const view = packageView(profile)
  expect(view.tabs[0]!.label()).toBe('海盐')
  expect(view.tabs[0]!.items).toEqual(['coast:item:salt'])
  expect(() => packageView({ ...profile, root: 'another' })).toThrow('cv:uiDenied')
  for (const bad of [
    '{',
    '{}',
    JSON.stringify({ tabs: [{ ...group, label: 'absent' }] }),
    JSON.stringify({ tabs: [{ ...group, items: ['../a'] }] }),
    JSON.stringify({ tabs: [{ ...group, items: ['coast:block:salt'] }] }),
    JSON.stringify({ tabs: [{ ...group, icon: 'coast:salt' }] }),
    JSON.stringify({ tabs: Array(11).fill(group) }),
  ]) {
    expect(() => packageView({ ...profile, packages: [{ ...root, creative: bad }] })).toThrow(
      'cv:uiInvalid',
    )
  }
})

it('keeps the official world names tied to their world IDs when switching languages', async () => {
  const { i18n } = await import('../i18n')
  const { dimension } = packageView(await loadProfile(profiles.default!))
  const ids = ['craftverse:world:overworld', 'craftverse:world:nether', 'craftverse:world:end']
  const previous = i18n.global.locale.value
  try {
    i18n.global.locale.value = 'zh-CN'
    expect(ids.map(dimension)).toEqual(['主世界', '下界', '终末之地'])
    i18n.global.locale.value = 'en-US'
    expect(ids.map(dimension)).toEqual(['Overworld', 'Nether', 'The End'])
  } finally {
    i18n.global.locale.value = previous
  }
})

it('looks up a shared local name by both package and content type', () => {
  const root = {
    manifest: '{"id":"aerie"}',
    digest: 'aerie',
    zh: JSON.stringify({ dimension_reef: '云礁', item_reef: '礁石', effect_reef: '浮力' }),
  }
  const view = packageView({ root: 'aerie', roots: { aerie: '*' }, packages: [root] })
  expect(view.dimension('aerie:world:reef')).toBe('云礁')
  expect(view.name('aerie:item:reef')).toBe('礁石')
  expect(view.effect('aerie:effect:reef')).toBe('浮力')
  expect(view.dimension('aerie:dimension:reef')).toBe('aerie:dimension:reef')
})
