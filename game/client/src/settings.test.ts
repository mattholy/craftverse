// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { h, nextTick, ref } from 'vue'
import { useGamepad } from './gamepad'
import { i18n, msg, selectLocale } from './i18n'
import { defaults, preferences, renderSize, settingsKey } from './settings'
import SettingsPanel, { horizonStatus } from './SettingsPanel.vue'

afterEach(() => {
  localStorage.removeItem(settingsKey)
  i18n.global.locale.value = 'zh-CN'
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('uses native pixels up to each preset cap while preserving the aspect ratio', () => {
  expect(renderSize('economy', 1920, 1080, 1)).toEqual([1920, 1080])
  expect(renderSize('balanced', 1920, 1080, 2)).toEqual([2560, 1440])
  expect(renderSize('fine', 3840, 2160, 1)).toEqual([3200, 1800])
  expect(renderSize('cine', 1920, 1080, 2)).toEqual([3840, 2160])
  expect(renderSize('cine', 1366, 768, 1)).toEqual([1366, 768])
  expect(renderSize('cine', 5120, 1440, 1)).toEqual([3840, 1080])
  expect(renderSize('economy', 1080, 1920, 1)).toEqual([608, 1080])
})

it('uses the preset for omitted fields and keeps explicit overrides from existing settings', () => {
  const load = (value: object) => {
    localStorage.setItem(settingsKey, JSON.stringify(value))
    return preferences()
  }
  expect(load({ quality: 'cine' })).toEqual({
    ...defaults,
    quality: 'cine',
    distance: 2048,
    budget: 131072,
  })
  expect(load({ quality: 'economy', distance: 0 })).toMatchObject({ distance: 0, budget: 16384 })
  expect(load({ distance: 2048 })).toMatchObject({ distance: 2048, budget: 32768 })
  const previous = { ...defaults, quality: 'fine', distance: 128, budget: 768, jump: 'KeyQ' }
  expect(load(previous)).toEqual(previous)
  for (const quality of ['constructor', ['cine'], 'invalid'])
    expect(load({ quality, distance: 64 })).toEqual(defaults)
})

it.each([
  ['zh-CN', '低', '中', '高'],
  ['en-US', 'Low', 'Medium', 'High'],
  ['fr-FR', '低', '中', '高'],
])(
  'localizes the four targets and restores the chosen profile in %s',
  async (locale, ...labels) => {
    i18n.global.locale.value = selectLocale([locale])
    const wrapper = mount(SettingsPanel, { props: { settings: defaults } })
    await wrapper.get('.categories button').trigger('click')
    const buttons = wrapper.findAll('[data-quality]')
    expect(wrapper.get('#quality-hint').text()).toMatch(/淡出|fades/)
    expect(buttons.map((b) => b.get('strong').text())).toEqual([...labels, 'Cine'])
    expect(buttons.map((b) => b.get('small').text())).toEqual([
      '1 km · 1080p',
      '4 km · 1440p',
      '8 km · 1800p',
      '32 km · 4K',
    ])
    expect(wrapper.get('[aria-pressed="true"]').attributes('data-quality')).toBe('balanced')
    const cine = wrapper.get('[data-quality="cine"]')
    await cine.trigger('click')
    expect(wrapper.emitted('change')).toEqual([
      [{ ...defaults, quality: 'cine', distance: 2048, budget: 131072 }],
    ])
    await wrapper.get('select').setValue('0')
    expect(wrapper.find('[aria-pressed="true"]').exists()).toBe(false)
    expect(preferences().distance).toBe(0)
    await cine.trigger('click')
    expect(preferences().distance).toBe(2048)
    expect(cine.attributes('aria-pressed')).toBe('true')
    wrapper.unmount()
  },
)

it('keeps sampled previews pending through upload and shows settled budget reductions', async () => {
  const wrapper = mount(SettingsPanel, { props: { settings: defaults } })
  await wrapper.get('.categories button').trigger('click')
  for (const [requested, actual, work, detail, label] of [
    [0, 0, 0, 0, '已关闭'],
    [256, 0, 1, 3, '正在准备预览'],
    [256, 256, 1, 4, '预览细化中'],
    [256, 128, 1, 2, '预览细化中'],
    [256, 256, 0, 4, '完整细节已就绪'],
    [256, 0, 0, 1, '仅显示近景'],
    [256, 256, 0, 3, '已自动降低细节'],
    [256, 128, 0, 4, '视距已缩短'],
    [256, 128, 0, 2, '已缩短视距并降低细节'],
  ] as const) {
    const range = new Uint32Array([requested, actual, 65536, 0, work, detail, 100, 0])
    const state = msg(horizonStatus(range))
    await wrapper.setProps({ horizon: { requested, actual, budget: 64, state } })
    const output = wrapper.get('.video output:last-of-type').text()
    expect(output).toContain(label)
    expect(output).not.toContain('100%')
    if (work) expect(output).not.toContain('就绪')
  }
  i18n.global.locale.value = 'en-US'
  await nextTick()
  expect(wrapper.text()).toContain('Reduced distance and detail')
  wrapper.unmount()
})

it('selects Cine and returns to the settings menu with a standard controller', async () => {
  let frame: () => void
  let key = -1
  vi.stubGlobal('requestAnimationFrame', (tick: () => void) => {
    frame = tick
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', vi.fn())
  vi.stubGlobal('navigator', {
    getGamepads: () => [
      {
        connected: true,
        mapping: 'standard',
        index: 0,
        axes: [0, 0],
        buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === key })),
      },
    ],
  })
  vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  // jsdom has no layout. Make mounted controls visible to the gamepad navigator.
  vi.spyOn(HTMLElement.prototype, 'getClientRects').mockReturnValue(
    Object.assign([new DOMRect()], { item: () => null }),
  )
  const wrapper = mount(
    {
      setup() {
        useGamepad(ref(defaults))
        return () =>
          h('div', { class: 'session configuring', 'data-paused': 'true' }, [
            h(SettingsPanel, { settings: defaults }),
          ])
      },
    },
    { attachTo: document.body },
  )
  const press = async (button: number) => {
    key = button
    frame()
    key = -1
    frame()
    await nextTick()
  }
  await press(0)
  for (let i = 0; i < 4; i++) await press(15)
  expect(document.activeElement).toBe(wrapper.get('[data-quality="cine"]').element)
  await press(0)
  expect(preferences().quality).toBe('cine')
  await press(1)
  expect(wrapper.find('.categories').exists()).toBe(true)
  wrapper.unmount()
})
