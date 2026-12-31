// @vitest-environment jsdom
import { expect, it } from 'vitest'
import { resolveThemes, selectedTheme } from './theme'
import { defaults, preferences, settingsKey } from '../settings'

it('resolves per-token priority, rejects unsafe layers atomically and restores defaults', () => {
  const layer = (owner: string, tokens: unknown) => ({
    owner,
    raw: JSON.stringify({ format: 1, tokens }),
  })
  const a = layer('a', { radius: 6, surface: '#111111' })
  const b = layer('b', { radius: 2 })
  const theme = resolveThemes([
    a,
    b,
    layer('url', { radius: 0, surface: 'url(https://example.invalid)' }),
    layer('hidden', { visibility: 'hidden' }),
    layer('overlay', { radius: 9999 }),
    layer('low_contrast', { accent: '#000000' }),
    { owner: 'broken', raw: '{' },
  ])
  expect(theme.sources).toEqual({ radius: 'b', surface: 'a' })
  expect(theme.style).toEqual({ '--cv-surface': '#111111', '--cv-radius': '2px' })
  expect(theme.rejected).toEqual(['url', 'hidden', 'overlay', 'low_contrast', 'broken'])
  expect(resolveThemes([b, a]).sources.radius).toBe('a')
  expect(selectedTheme('pine').sources.accent).toBe('pine')
  expect(selectedTheme('default').style).toEqual({})
})

it('retains custom controls when reading preferences saved before UI themes', () => {
  localStorage.setItem(
    settingsKey,
    JSON.stringify({ ...defaults, forward: 'KeyI', theme: undefined, trail: undefined }),
  )
  expect(preferences()).toEqual({ ...defaults, forward: 'KeyI' })
  localStorage.removeItem(settingsKey)
})
