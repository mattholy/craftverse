import { test, expect } from 'vitest'
import { broker } from '../../signaling'

test('room leases, capacity, capabilities and single delivery', () => {
  const send = broker()
  const room = send({ op: 'open' }, 0)
  const invite = { code: room.code }
  const offer = 'v=0\r\nm=application 9 UDP/DTLS/SCTP webrtc-datachannel\r\n'
  expect(send({ ...invite, op: 'offer', offer: '{"world":1}' }, 0).error).toBeTruthy()
  const ticket = send({ ...invite, op: 'offer', offer }, 0).ticket
  expect(send({ ...invite, op: 'poll' }, 1).offers).toBeUndefined()
  expect(send({ ...invite, op: 'answer', ticket, answer: offer }, 1).error).toBeTruthy()
  expect(send({ ...room, op: 'poll' }, 1).offers).toEqual([{ ticket, offer }])
  for (let i = 1; i < 8; i++) send({ ...invite, op: 'offer', offer }, 1)
  expect(send({ ...invite, op: 'offer', offer }, 1).error).toBe('full')
  send({ ...room, op: 'answer', ticket, answer: offer }, 1)
  const wait = { ...invite, op: 'wait', ticket }
  expect(send(wait, 2).answer).toBe(offer)
  expect(send(wait, 3).answer).toBeUndefined()
  send({ ...room, op: 'close' }, 4)
  expect(send({ ...invite, op: 'offer', offer }, 5).error).toBe('expired')
  const abandoned = send({ op: 'open' }, 10)
  expect(send({ ...abandoned, op: 'poll' }, 15010).error).toBe('expired')
  const active = send({ op: 'open' }, 20000)
  for (let t = 20000; t < 320000; t += 10000)
    expect(send({ ...active, op: 'poll' }, t).offers).toEqual([])
  expect(send({ ...active, op: 'poll' }, 320000).error).toBe('expired')
})
