// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import { h, nextTick, ref } from 'vue'
import { useGamepad } from './gamepad'
import { i18n, msg, selectLocale } from './i18n'
import { activeVideo, defaults, preferences, renderSize, settingsKey, valid } from './settings'
import SettingsPanel, { horizonStatus } from './SettingsPanel.vue'

afterEach(() => {
  localStorage.removeItem(settingsKey)
  i18n.global.locale.value = 'zh-CN'
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
})

it('uses native pixels up to each preset cap while preserving the aspect ratio', () => {
  expect(renderSize(720, 1920, 1080, 1)).toEqual([1280, 720])
  expect(renderSize(1080, 1920, 1080, 1)).toEqual([1920, 1080])
  expect(renderSize(1440, 1920, 1080, 2)).toEqual([2560, 1440])
  expect(renderSize(1800, 3840, 2160, 1)).toEqual([3200, 1800])
  expect(renderSize(2160, 1920, 1080, 2)).toEqual([3840, 2160])
  expect(renderSize(2160, 1366, 768, 1)).toEqual([1366, 768])
  expect(renderSize(2160, 5120, 1440, 1)).toEqual([3840, 1080])
  expect(renderSize(1080, 1080, 1920, 1)).toEqual([608, 1080])
})

it('uses the preset for omitted fields and keeps explicit overrides from existing settings', () => {
  const load = (value: object) => {
    localStorage.setItem(settingsKey, JSON.stringify(value))
    return preferences()
  }
  expect(activeVideo(load({ quality: 'cine' }))).toEqual({
    height: 2160,
    distance: 2048,
    budget: 131072,
  })
  expect(load({ quality: 'economy', distance: 0 })).toMatchObject({
    quality: 'custom',
    customVideo: { height: 1080, distance: 0, budget: 16384 },
  })
  expect(activeVideo(load({ distance: 2048 }))).toEqual({
    height: 1440,
    distance: 2048,
    budget: 32768,
  })
  expect(load({ quality: 'fine', distance: 128, budget: 768, jump: 'KeyQ' })).toEqual({
    ...defaults,
    quality: 'custom',
    customVideo: { height: 1800, distance: 128, budget: 768 },
    jump: 'KeyQ',
  })
  expect(load({ quality: 'balanced', distance: 256, budget: 32768 })).toEqual(defaults)
  for (const customVideo of [
    null,
    {},
    { height: 5000, distance: 64, budget: 16384 },
    { height: 720, distance: 12, budget: 16384 },
    { height: 1080, distance: 64, budget: -1 },
  ])
    expect(load({ quality: 'custom', customVideo })).toEqual(defaults)
  for (const quality of ['constructor', ['cine'], 'invalid'])
    expect(load({ quality, distance: 64 })).toEqual(defaults)
})

it.each([
  ['zh-CN', '低', '中', '高', 'Cine', '自定义'],
  ['en-US', 'Low', 'Medium', 'High', 'Cine', 'Custom'],
  ['fr-FR', '低', '中', '高', 'Cine', '自定义'],
])('shows only the five quality names in %s', async (locale, ...labels) => {
  i18n.global.locale.value = selectLocale([locale])
  const wrapper = mount(SettingsPanel, { props: { settings: defaults } })
  await wrapper.get('.categories button').trigger('click')
  expect(wrapper.findAll('[data-quality]').map((b) => b.text())).toEqual(labels)
  expect(wrapper.get('[aria-pressed="true"]').attributes('data-quality')).toBe('balanced')
  wrapper.unmount()
})

it('remembers a custom combination through preset changes, reopening and reset', async () => {
  const wrapper = mount(SettingsPanel, { props: { settings: defaults } })
  await wrapper.get('.categories button').trigger('click')
  await wrapper.get('[data-quality="cine"]').trigger('click')
  const custom = wrapper.get('[data-quality="custom"]')
  await custom.trigger('click')
  const values = () => wrapper.findAll('select').map((el) => el.element.value)
  expect(values()).toEqual(['2160', '2048', '131072'])
  expect(custom.attributes('aria-pressed')).toBe('true')
  const [height, distance, budget] = wrapper.findAll('select')
  await height!.setValue('720')
  await distance!.setValue('0')
  await budget!.setValue('8192')
  expect(activeVideo(preferences())).toEqual({ height: 720, distance: 0, budget: 8192 })
  await wrapper.get('[data-quality="fine"]').trigger('click')
  expect(values()).toEqual(['1800', '512', '65536'])
  wrapper.unmount()

  const reopened = mount(SettingsPanel, { props: { settings: preferences() } })
  await reopened.get('.categories button').trigger('click')
  await reopened.get('[data-quality="custom"]').trigger('click')
  expect(activeVideo(preferences())).toEqual({ height: 720, distance: 0, budget: 8192 })
  await reopened.get('[data-quality="balanced"]').trigger('click')
  await reopened.get('select').setValue('1080')
  expect(preferences().quality).toBe('custom')
  expect(activeVideo(preferences())).toEqual({ height: 1080, distance: 256, budget: 32768 })
  await reopened.get('form').trigger('submit')
  await reopened.get('.reset').trigger('click')
  expect(preferences()).toEqual(defaults)
  reopened.unmount()
})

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

it('switches from Cine to Custom, adjusts resolution and returns with a controller', async () => {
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
  await press(15)
  await press(0)
  expect(preferences().quality).toBe('custom')
  await press(13)
  expect(document.activeElement).toBe(wrapper.get('select').element)
  expect(wrapper.get('select').element.value).toBe('2160')
  await press(14)
  expect(wrapper.get('select').element.value).toBe('1800')
  expect(activeVideo(preferences()).height).toBe(1800)
  await press(1)
  expect(wrapper.find('.categories').exists()).toBe(true)
  wrapper.unmount()
})

it('upgrades the original gamepad layout without losing custom keys or reserving mod buttons twice', () => {
  const legacy = {
    jump: 0,
    crouch: 10,
    sprint: 11,
    flight: 3,
    inventory: 2,
    dig: 7,
    place: 6,
    previous: 4,
    next: 5,
  }
  localStorage.setItem(
    settingsKey,
    JSON.stringify({ padBindings: legacy, padStyle: 'playstation', sprint: 'KeyZ' }),
  )
  expect(preferences()).toMatchObject({
    padBindings: defaults.padBindings,
    padStyle: 'playstation',
    sprint: 'KeyZ',
    crawl: 'KeyC',
  })
  localStorage.setItem(
    settingsKey,
    JSON.stringify({
      padBindings: { ...legacy, jump: 12 },
      bindings: { mod: { pad: '11', key: '' } },
    }),
  )
  const s = preferences()
  expect(s.padBindings.jump).toBe(12)
  expect(Object.values(s.padBindings)).not.toContain(11)
  expect(s.bindings.mod?.pad).toBe('11')
  const occupied = ['8', '11', '12', '13', '14', '15']
  localStorage.setItem(
    settingsKey,
    JSON.stringify({
      padBindings: { ...legacy, sprint: 3, flight: 11 },
      bindings: Object.fromEntries(occupied.map((pad) => [pad, { pad, key: '' }])),
    }),
  )
  const crowded = preferences()
  expect(crowded.padBindings.sprint).toBe(3)
  expect(crowded.padBindings.chat).toBe(-1)
  expect(valid(crowded, occupied)).toBe(true)
})
