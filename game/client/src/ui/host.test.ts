// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { it, expect, vi } from 'vitest'
import { createUi, type View } from './host'
import UiPanel from './UiPanel.vue'

it('detaches the previous workshop before a queued button can send another command', async () => {
  const ui = createUi()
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
