// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { it, expect, vi } from 'vitest'
import { profiles } from 'virtual:cv-games'
import { packageView, loadProfile } from '../games'
import { createUi, type View } from './host'
import UiPanel from './UiPanel.vue'

it('detaches the previous workshop before a queued button can send another command', async () => {
  const ui = createUi(false, packageView(await loadProfile(profiles.p10!)), true)
  expect(ui.slotLabel(2)).toEqual(ui.slotLabel(0))
  expect(ui.slotLabel(1)).not.toEqual(ui.slotLabel(0))
  const [kiln] = ui.registry.list('container')
  const send = vi.fn()
  const detach = ui.attach({
    read: () =>
      ({
        items: { workshop: { kiln: { output: { item: 'craftverse:brick', count: 1 } } } },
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
  const ui = createUi(false, packageView(await loadProfile(profiles.default!)))
  ui.registry.register(
    JSON.stringify({
      format: 1,
      panels: [
        {
          id: 'test:demo',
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
  const group = { label: 'stone', icon: 'coast:salt', items: ['coast:salt', 'coast:salt'] }
  const root = {
    manifest: '{"id":"coast"}',
    zh: '{"stone":"海盐"}',
    digest: 'coast',
    creative: JSON.stringify({ tabs: [group] }),
  }
  const profile = { root: 'coast', roots: { coast: '*' }, packages: [root] }
  const view = packageView(profile)
  expect(view.tabs[0]!.label()).toBe('海盐')
  expect(view.tabs[0]!.items).toEqual(['coast:salt'])
  expect(() => packageView({ ...profile, root: 'another' })).toThrow('cv:uiDenied')
  for (const bad of [
    '{',
    '{}',
    JSON.stringify({ tabs: [{ ...group, label: 'absent' }] }),
    JSON.stringify({ tabs: [{ ...group, items: ['../a'] }] }),
    JSON.stringify({ tabs: Array(11).fill(group) }),
  ]) {
    expect(() => packageView({ ...profile, packages: [{ ...root, creative: bad }] })).toThrow(
      'cv:uiInvalid',
    )
  }
})
