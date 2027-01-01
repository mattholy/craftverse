import { expect, test, vi } from 'vitest'
import { destination, exact, connect, localClient } from './transport'

test('only accepts the pinned loopback service', () => {
  const url = 'https://127.0.0.1:8443/play'
  const pin = '#' + 'ab'.repeat(32)
  expect(destination(url + pin)).toEqual({ url, value: new Uint8Array(32).fill(171) })
  for (const input of [
    url,
    url + pin + '0',
    url + '?token' + pin,
    url.replace('8443', '65536') + pin,
    url.replace('127.0.0.1', 'example.org') + pin,
    url.replace('https', 'http') + pin,
  ])
    expect(() => destination(input)).toThrow('cv:serverAddress')
})

test('reads bounded binary frames across split and joined stream writes', async () => {
  const stream = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(Uint8Array.of(0))
      controller.enqueue(Uint8Array.of(2, 3, 4, 5))
      controller.close()
    },
  })
  const read = exact(stream.getReader())
  expect(await read(2)).toEqual(Uint8Array.of(0, 2))
  expect(await read(2)).toEqual(Uint8Array.of(3, 4))
  await expect(read(16385)).rejects.toThrow('cv:transport')
  await expect(read(2)).rejects.toThrow('cv:transport')
})

test('embedded and non-local clients cannot reach the transport constructor', async () => {
  const attempt = vi.fn()
  try {
    vi.stubGlobal(
      'WebTransport',
      class {
        constructor() {
          attempt()
        }
        get datagrams() {
          return undefined
        }
      },
    )
    for (const [hostname, embedded] of [
      ['localhost', true],
      ['127.0.0.1', true],
      ['example.org', false],
      ['', false],
    ] as const) {
      const frame = { top: {}, isSecureContext: true }
      if (!embedded) frame.top = frame
      vi.stubGlobal('window', frame)
      vi.stubGlobal('location', { hostname, protocol: 'https:' })
      expect(localClient()).toBe(false)
      await expect(
        connect('https://127.0.0.1:4433/play#' + 'ab'.repeat(32), new AbortController().signal),
      ).rejects.toThrow('cv:transport')
    }
    expect(attempt).not.toHaveBeenCalled()
  } finally {
    vi.unstubAllGlobals()
  }
})
