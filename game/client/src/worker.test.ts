// @vitest-environment jsdom
import { afterEach, expect, it, vi } from 'vitest'
import { ping } from './worker'

afterEach(() => {
  vi.unstubAllGlobals()
  vi.useRealTimers()
})

it('settles an interrupted ping and removes the worker and timeout', async () => {
  vi.useFakeTimers()
  const terminate = vi.fn()
  vi.stubGlobal(
    'Worker',
    class {
      terminate = terminate
      postMessage() {}
    },
  )
  const controller = new AbortController()
  const pending = ping(controller.signal)
  controller.abort()
  await expect(pending).rejects.toBe(controller.signal.reason)
  expect(terminate).toHaveBeenCalledOnce()
  expect(vi.getTimerCount()).toBe(0)
})

it('cleans up after a synchronous post failure', async () => {
  vi.useFakeTimers()
  const terminate = vi.fn()
  vi.stubGlobal(
    'Worker',
    class {
      terminate = terminate
      postMessage() {
        throw new Error('post')
      }
    },
  )
  await expect(ping(new AbortController().signal)).rejects.toThrow(/^cv:worker:/)
  expect(terminate).toHaveBeenCalledOnce()
  expect(vi.getTimerCount()).toBe(0)
})
