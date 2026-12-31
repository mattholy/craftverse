// @vitest-environment jsdom
import { mount, flushPromises } from '@vue/test-utils'
import { it, expect, vi, afterEach } from 'vitest'
import { msg, t } from './i18n'
import App from './App.vue'
import { probe } from './probe'
// Boot tests run without IndexedDB. Browser tests exercise the real identity vault.
vi.mock('./identity/vault', () => ({ loadIdentities: async () => ({ list: [] }) }))
vi.mock('./probe', () => ({ probe: vi.fn() }))
const render = () => mount(App, { global: { stubs: { SceneCanvas: true, Diagnostics: true } } })
afterEach(() => vi.resetAllMocks())
it('shows loading until the engine responds', async () => {
  vi.mocked(probe).mockResolvedValueOnce(msg('app.development'))
  const view = render()
  expect(view.get('footer').attributes('data-state')).toBe('loading')
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('ready')
  view.unmount()
})
it('retries a failed probe without mounting again', async () => {
  let finish!: (value: ReturnType<typeof msg>) => void
  vi.mocked(probe)
    .mockRejectedValueOnce(new Error('cv:resource'))
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve
      }),
    )
  const view = render()
  const initial = view.get('main').element
  await flushPromises()
  expect(view.get('footer').text()).toContain(t('errors.resource'))
  expect(view.get('footer').attributes('data-state')).toBe('failed')
  await view.get('footer button').trigger('click')
  expect(view.get('footer').attributes('data-state')).toBe('retrying')
  finish(msg('app.development'))
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('ready')
  expect(view.get('main').element).toBe(initial)
  expect(probe).toHaveBeenCalledTimes(2)
  view.unmount()
})

it('resumes only interrupted boots and ignores a late result from the old page', async () => {
  let finishOld!: (value: ReturnType<typeof msg>) => void
  let finishNew!: (value: ReturnType<typeof msg>) => void
  vi.mocked(probe)
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishOld = resolve
        }),
    )
    .mockImplementationOnce(
      () =>
        new Promise((resolve) => {
          finishNew = resolve
        }),
    )
  const view = render()
  const hide = () => window.dispatchEvent(new Event('pagehide'))
  const show = () => window.dispatchEvent(new Event('pageshow'))
  show()
  hide()
  hide()
  show()
  show()
  expect(vi.mocked(probe).mock.calls[0]![0].aborted).toBe(true)
  expect(probe).toHaveBeenCalledTimes(2)
  finishOld(msg('app.development'))
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('loading')
  finishNew(msg('app.development'))
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('ready')
  hide()
  show()
  expect(probe).toHaveBeenCalledTimes(2)
  view.unmount()
})

it('cancels a pending boot on unmount without restarting it on pageshow', () => {
  vi.mocked(probe).mockImplementationOnce(() => new Promise(() => {}))
  const view = render()
  view.unmount()
  expect(vi.mocked(probe).mock.calls[0]![0].aborted).toBe(true)
  window.dispatchEvent(new Event('pageshow'))
  expect(probe).toHaveBeenCalledTimes(1)
})
