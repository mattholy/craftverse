import { expect, test } from 'vitest'
import { destination } from './transport'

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
