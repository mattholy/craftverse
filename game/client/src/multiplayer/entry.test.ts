import { afterEach, expect, test, vi } from 'vitest'
import { invite, request } from './invite'
import { sharing, type Host } from './room'
import { joinRoom, serve } from './rtc'
import { localClient, type Presence } from './transport'

// Embedded, unverified, and non-loopback entries must stop before reading a
// world, signing a proof, fetching a catalog, or sending signaling traffic.
afterEach(() => vi.unstubAllGlobals())
test('only a secure top-level loopback page can open or join a room', async () => {
  const io = vi.fn()
  vi.stubGlobal('fetch', io)
  vi.stubGlobal('RTCPeerConnection', io)
  const signal = new AbortController().signal
  for (const [hostname, protocol, embedded, secure] of [
    ['localhost', 'http:', true, true],
    ['127.0.0.1', 'https:', true, true],
    ['example.org', 'https:', false, true],
    ['localhost', 'http:', false, undefined],
    ['localhost', 'file:', false, true],
  ] as const) {
    const frame = { top: {}, isSecureContext: secure }
    if (!embedded) frame.top = frame
    vi.stubGlobal('window', frame)
    vi.stubGlobal('location', { hostname, protocol })
    expect(localClient()).toBe(false)
    const host = {} as Host
    const room = sharing(signal, io)
    await room.open(host)
    expect(room.active.value).toBeUndefined()
    expect(() => serve(host, signal, io, io)).toThrow('cv:roomPath')
    await expect(invite(signal, io, io)).rejects.toThrow('cv:roomPath')
    await expect(joinRoom('invalid', signal, {} as Presence)).rejects.toThrow('cv:roomPath')
    await expect(request(signal, 'ice')).rejects.toThrow('cv:roomPath')
    expect(io).not.toHaveBeenCalled()
  }
  const frame = { top: {}, isSecureContext: true }
  frame.top = frame
  vi.stubGlobal('window', frame)
  vi.stubGlobal('location', { hostname: 'localhost', protocol: 'http:' })
  expect(localClient()).toBe(true)
})
