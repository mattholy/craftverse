import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { forgetVisit, lastVisit, rememberVisit } from './visits'

const first = { publicKey: 'A'.repeat(43), name: 'River', fingerprint: 'a'.repeat(16) }
const second = { publicKey: 'B'.repeat(43), name: 'River', fingerprint: 'b'.repeat(16) }
const characters = [first, second]
const local = { world: 'one' }
const online = { world: 'one', server: 'host' }

beforeEach(() => {
  const data = new Map<string, string>()
  vi.stubGlobal('localStorage', {
    getItem: (key: string) => data.get(key),
    setItem: (key: string, value: string) => data.set(key, value),
    removeItem: (key: string) => data.delete(key),
  })
})
afterEach(() => vi.unstubAllGlobals())

it('resolves a visit by key even after a rename or removal', () => {
  rememberVisit(local, first)
  const renamed = { ...first, name: 'Mountain' }
  expect(lastVisit(local, [second, renamed])?.character).toEqual(renamed)
  expect(lastVisit(local, [second])).toEqual({
    character: undefined,
    fingerprint: first.fingerprint,
  })
  forgetVisit(local)
  expect(lastVisit(local, characters)).toBeUndefined()
})

it('separates local, server and world history, tracking the latest online session', () => {
  rememberVisit(local, first)
  expect(lastVisit('multiplayer', characters)).toBeUndefined()
  rememberVisit(online, second)
  expect(lastVisit(online, characters)?.character).toEqual(second)
  expect(lastVisit('multiplayer', characters)?.character).toEqual(second)
  expect(lastVisit({ ...online, server: 'another' }, characters)).toBeUndefined()
  expect(lastVisit({ ...online, world: 'two' }, characters)).toBeUndefined()
  rememberVisit({ ...online, world: 'two' }, first)
  expect(lastVisit('multiplayer', characters)?.character).toEqual(first)
  expect(lastVisit(online, characters)?.character).toEqual(second)
  expect(lastVisit(local, characters)?.character).toEqual(first)
})

it('treats unavailable or damaged preferences as missing history', () => {
  vi.stubGlobal('localStorage', {
    getItem: () => '{',
    setItem: () => {
      throw new Error()
    },
  })
  expect(() => rememberVisit(local, first)).not.toThrow()
  expect(lastVisit(local, characters)).toBeUndefined()
})
