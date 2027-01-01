import { afterEach, expect, test, vi } from 'vitest'
import { Replica } from './replica'
import { Pipe } from './rtc'

function motion(game: Replica, tick: number, last: number, ack = 0) {
  game.motion(
    JSON.stringify({
      scope: 'example:world:home',
      tick,
      last,
      ack,
      eye: [1, 2, 3],
      yaw: 0,
      pitch: 0,
      target: [],
      peers: [],
    }),
  )
}

test('an early refusal can consume a serial while a busy tick leaves it reusable', () => {
  const game = new Replica()
  const numbers: number[] = []
  game.send = (text) => numbers.push(JSON.parse(text).n)
  motion(game, 1, 0)
  game.order('strike')
  game.result('rejected', 1)
  game.order('strike')
  motion(game, 2, 1)
  game.order('strike')
  game.result('busy', 1)
  motion(game, 3, 1)
  game.order('strike')
  game.result('stale', 2)
  game.order('strike')
  motion(game, 4, 2)
  game.order('strike')
  expect(numbers).toEqual([1, 2, 2, 3])
})

test('one-way loss cannot permanently move the next drive beyond the server window', () => {
  const game = new Replica()
  const seen: { seq: number; forward: number }[] = []
  game.drive = (text) => seen.push(JSON.parse(text))
  for (let i = 1; i <= 500; i++) {
    motion(game, i, 0)
    game.move(new Set(['KeyW']))
  }
  game.move(new Set())
  expect(Math.max(...seen.map((v) => v.seq))).toBe(256)
  expect(seen.at(-1)).toMatchObject({ seq: 256, forward: 0 })
  motion(game, 501, 0, 256)
  game.move(new Set(['KeyS']))
  expect(seen.at(-1)).toMatchObject({ seq: 257, forward: -1 })
})

function pipe() {
  vi.useFakeTimers()
  vi.stubGlobal('window', globalThis)
  const pc = { createDataChannel: () => ({ send: vi.fn(), bufferedAmount: 0 }), close: vi.fn() }
  return new Pipe(pc as unknown as RTCPeerConnection, new AbortController().signal)
}
function deliver(p: Pipe, data: string) {
  p.control.onmessage?.call(p.control, { data } as MessageEvent)
}
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

test('an early heartbeat cannot disable the disconnect timeout', () => {
  const p = pipe()
  deliver(p, 'null')
  p.admitted()
  p.admitted()
  vi.advanceTimersByTime(10500)
  expect(p.life.signal.aborted).toBe(true)
  expect(p.pc.close).toHaveBeenCalledOnce()
})

test('bounded control queue retires all old input on overflow and a new pipe can resume', async () => {
  const p = pipe()
  for (let i = 0; i < 64; i++) deliver(p, JSON.stringify({ n: i }))
  expect(p.life.signal.aborted).toBe(false)
  deliver(p, '{}')
  expect(p.life.signal.aborted).toBe(true)
  await expect(p.read()).rejects.toThrow()
  vi.useRealTimers()
  const fresh = pipe()
  deliver(fresh, '{"n":1}')
  expect(await fresh.read()).toEqual({ n: 1 })
  fresh.close()
})
