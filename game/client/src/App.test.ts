// @vitest-environment jsdom
import { mount, flushPromises } from '@vue/test-utils'
import { it, expect, vi, afterEach } from 'vitest'
import App from './App.vue'
import { probe } from './probe'
vi.mock('./probe', () => ({ probe: vi.fn() }))
const render = () => mount(App, { global: { stubs: { SceneCanvas: true, Diagnostics: true } } })
afterEach(() => vi.resetAllMocks())
it('shows loading until the engine responds', async () => {
  vi.mocked(probe).mockResolvedValueOnce('dev')
  const view = render()
  expect(view.get('footer').attributes('data-state')).toBe('loading')
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('ready')
  view.unmount()
})
it('retries a failed probe without mounting again', async () => {
  let finish!: (value: string) => void
  vi.mocked(probe)
    .mockRejectedValueOnce(new Error('offline'))
    .mockReturnValueOnce(
      new Promise((resolve) => {
        finish = resolve
      }),
    )
  const view = render()
  const initial = view.get('main').element
  await flushPromises()
  expect(view.get('footer').text()).toContain('offline')
  expect(view.get('footer').attributes('data-state')).toBe('failed')
  await view.get('footer button').trigger('click')
  expect(view.get('footer').attributes('data-state')).toBe('retrying')
  finish('dev')
  await flushPromises()
  expect(view.get('footer').attributes('data-state')).toBe('ready')
  expect(view.get('main').element).toBe(initial)
  expect(probe).toHaveBeenCalledTimes(2)
  view.unmount()
})
