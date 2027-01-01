import { expect, test } from 'vitest'
import { destination, exact } from './transport'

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
