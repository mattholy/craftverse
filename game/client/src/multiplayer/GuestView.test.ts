// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { h, markRaw, nextTick, ref } from 'vue'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { defaults } from '../settings'
import { useGamepad } from '../gamepad'
import { i18n, selectLocale } from '../i18n'
import GuestView from './GuestView.vue'
import { Replica } from './replica'

vi.mock('./view', () => ({ view: () => () => {} }))
vi.mock('./guestIcons', () => ({ guestIcons: async () => ({}) }))
const initial = i18n.global.locale.value
beforeEach(() => {
  i18n.global.locale.value = 'en-US'
  Object.assign(HTMLDialogElement.prototype, {
    showModal(this: HTMLDialogElement) {
      this.open = true
    },
    close(this: HTMLDialogElement) {
      this.open = false
    },
  })
})
afterEach(() => {
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  i18n.global.locale.value = initial
})
const scope = 'shoal:world:shore'
const item = 'shoal:item:sand'
const stack = { item, count: 3 }
const backpack = [null, stack, ...Array(34).fill(null)]
const panel = {
  kind: 'storage',
  block: 'shoal:block:crate',
  slots: [stack],
  output: null,
  progress: 0,
  revision: 19,
  backpack,
}
const target = [12, 4, 3, 0, 1, 0]
function setup(pad = false) {
  const game = markRaw(new Replica())
  game.name = () => 'Sand'
  const sent: unknown[] = []
  game.send = (packet) => sent.push(JSON.parse(packet).action)
  let tick = 0
  function update(snapshot: unknown, last: number, build = true) {
    ++tick
    game.motion(
      JSON.stringify({
        scope,
        last,
        tick,
        yaw: 0,
        pitch: 0,
        eye: [0, 0, 0],
        target,
        build,
        peers: [],
      }),
    )
    game.bulk(
      JSON.stringify({
        scope,
        last,
        tick,
        panel: snapshot,
        bag: backpack,
        sum: 0,
        edits: [],
        base: 0,
        revision: tick,
      }),
    )
    game.result('ok', last)
    return nextTick()
  }
  void update(null, 0)
  const wrapper = mount(
    {
      setup() {
        if (pad) useGamepad(ref({ ...defaults }))
        return () => h(GuestView, { game })
      },
    },
    { attachTo: document.body },
  )
  return { wrapper, update, sent }
}

test('a guest uses the selected slot and only an authorized builder sees a panel', async () => {
  const { wrapper, update, sent } = setup()
  try {
    const screen = wrapper.get('canvas')
    await screen.trigger('keydown', { code: 'Digit2' })
    expect(wrapper.get('[data-hotbar="1"]').attributes('aria-pressed')).toBe('true')
    expect(wrapper.get('[data-hotbar="1"]').attributes('aria-label')).toContain('Sand')
    await screen.trigger('contextmenu')
    expect(sent).toEqual([{ panel: { open: { slot: 1, target } } }])
    await update(panel, 1)
    expect(wrapper.get('dialog').element.open).toBe(true)
    const slot = wrapper.get('.workspace button')
    await slot.trigger('keydown', { code: 'Digit5' })
    expect(sent[1]).toEqual({
      panel: { table: { revision: 19, action: { hotbar: { from: ['grid', 0], index: 4 } } } },
    })
    await slot.trigger('keydown', { code: 'Escape' })
    await update({ ...panel, revision: 20 }, 2)
    expect(sent[2]).toEqual({ panel: 'close' })
    await update(null, 3)
    expect(wrapper.find('dialog').exists()).toBe(false)
    await update(panel, 3, false)
    expect(wrapper.find('[data-use], [data-hotbar], [data-block-panel]').exists()).toBe(false)
    await screen.trigger('keydown', { code: 'KeyR' })
    expect(sent).toHaveLength(3)
  } finally {
    wrapper.unmount()
  }
})

test('recipe placement sends only the issued revision and stable recipe ID', async () => {
  const { wrapper, update, sent } = setup()
  try {
    const use = wrapper.get('[data-use]')
    expect(use.text()).toBe('Use')
    i18n.global.locale.value = selectLocale(['it-IT'])
    await nextTick()
    expect(use.text()).toBe('使用')
    await use.trigger('click')
    const recipe = {
      id: 'shoal:recipe:brick',
      output: stack,
      category: 'building',
      inputs: [{ items: [item], count: 1 }, ...Array(8).fill(null)],
      available: true,
    }
    await update({ ...panel, kind: 'crafting', slots: Array(9).fill(null), recipes: [recipe] }, 1)
    await wrapper.get('.recipe-toggle').trigger('click')
    await wrapper.get('.results button').trigger('click')
    expect(sent[1]).toEqual({ panel: { table: { revision: 19, action: { recipe: recipe.id } } } })
  } finally {
    wrapper.unmount()
  }
})

test('controller quick move and Back stay in the guest dialog', async () => {
  let poll!: (time: number) => void
  const buttons = Array.from({ length: 16 }, () => ({ pressed: false }))
  vi.stubGlobal('requestAnimationFrame', (fn: typeof poll) => {
    poll = fn
    return 1
  })
  vi.stubGlobal('cancelAnimationFrame', vi.fn())
  vi.stubGlobal('navigator', {
    getGamepads: () => [{ connected: true, mapping: 'standard', index: 0, axes: [0, 0], buttons }],
  })
  vi.spyOn(document, 'hasFocus').mockReturnValue(true)
  const { wrapper, update, sent } = setup(true)
  try {
    await update(panel, 0)
    await nextTick()
    expect(document.activeElement).toBe(wrapper.get('.workspace button').element)
    buttons[3]!.pressed = true
    poll(100)
    expect(sent[0]).toEqual({ panel: { table: { revision: 19, action: { quick: ['grid', 0] } } } })
    await update({ ...panel, revision: 20 }, 1)
    buttons[1]!.pressed = true
    poll(150)
    expect(sent[1]).toEqual({ panel: 'close' })
  } finally {
    wrapper.unmount()
  }
})
