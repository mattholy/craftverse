import { expect, it, afterEach, vi } from 'vitest'
import { failure, i18n, msg, selectLocale, t } from './i18n'

afterEach(() => {
  i18n.global.locale.value = 'zh-CN'
  vi.restoreAllMocks()
})

it('uses the first supported browser preference or Simplified Chinese', () => {
  expect(selectLocale(['de-DE', 'EN_gb', 'zh-CN'])).toBe('en-US')
  expect(selectLocale(['zh-Hant-TW', 'en'])).toBe('zh-CN')
  expect(selectLocale(['en'])).toBe('en-US')
  expect(selectLocale(['ja-JP'])).toBe('zh-CN')
  expect(selectLocale([])).toBe('zh-CN')
})

it('retains structured notices and localizes native error parameters at render time', () => {
  const notice = msg('material.failed', { reason: failure('cv:textureSize:8') })
  expect(t(notice)).toContain('贴图尺寸必须为 8×8')
  i18n.global.locale.value = 'en-US'
  expect(t(notice)).toContain('Textures must be 8×8')
  expect(t(failure(new Error('cv:worker:3')))).toBe('Worker #3 failed to start')
})

it('keeps unknown browser and driver details out of user messages', () => {
  vi.spyOn(console, 'debug').mockImplementation(() => {})
  expect(t(failure('cv:device:driver details'))).toBe('无法创建设备')
  expect(t(failure('cv:toString'))).toBe(t('errors.unknown'))
  expect(t(failure(new Error('private')))).toBe(t('errors.unknown'))
})

it('formats quantities in the current language while keeping IDs intact', () => {
  for (const locale of ['zh-CN', 'en-US'] as const) {
    i18n.global.locale.value = locale
    expect(t('terrain.verified', { mode: msg('terrain.single'), count: 16384 })).toContain('16,384')
    expect(t('material.replaced', { name: 'lab:block:grass' })).toContain('lab:block:grass')
  }
})
