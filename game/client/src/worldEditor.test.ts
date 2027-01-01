// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import icon from '../../builtin/trail/icon.png?inline'
import CreateWorld from './CreateWorld.vue'
import { choosePack, publishWithPacks } from './worldEditor'
import { configureWorld } from './worlds'
import { empty } from './storage'
import { activeContent, fromDocuments, library, libraryKey, type Entry } from './ui/packs'

vi.mock('./worlds', () => ({ configureWorld: vi.fn() }))
const world = {
  id: crypto.randomUUID(),
  name: 'Hill',
  mode: 'creative' as const,
  seed: '42',
  night: false,
}
const other = crypto.randomUUID()
afterEach(() => {
  localStorage.removeItem(libraryKey)
  vi.unstubAllGlobals()
  vi.clearAllMocks()
})

function mixed(id = 'test', version = 1): Entry {
  const files = fromDocuments({
    'manifest.cv.json': JSON.stringify({
      format: 1,
      id,
      version: [version, 0, 0],
      type: ['mod', 'resource'],
      resources: ['shader'],
      short_desc: id,
      icon: 'assets/icon.png',
      config: 'ui/config.json',
    }),
    'assets/icon.png': icon.split(',')[1]!,
    'resources/effects.json': JSON.stringify({
      passes: [{ op: 'bloom', input: 'color', output: 'glow' }],
    }),
    'ui/panels.json': JSON.stringify({
      format: 1,
      panels: [
        {
          id: id + ':panel:meter',
          target: 'hud',
          title: 'title',
          children: [{ type: 'text', label: 'title' }],
        },
      ],
    }),
    'localization/zh-CN.json': JSON.stringify({ title: id }),
    'ui/config.json': JSON.stringify({
      format: 1,
      fields: [
        {
          key: 'meter',
          type: 'boolean',
          target: 'hud.visible',
          default: true,
          label: { 'zh-CN': '面板', 'en-US': 'Meter' },
        },
        {
          key: 'glow',
          type: 'integer',
          target: 'bloom.intensity',
          min: 0,
          max: 100,
          default: 45,
          label: { 'zh-CN': '辉光', 'en-US': 'Bloom' },
        },
      ],
    }),
  })
  return { files, worlds: [other], textures: [other], settings: { [other]: { glow: 7 } } }
}

it('renders only enabled sections of mixed packs and keeps hidden fields out of drafts', async () => {
  localStorage.setItem(libraryKey, JSON.stringify([mixed()]))
  vi.mocked(configureWorld).mockResolvedValue(world)
  const editor = mount(CreateWorld, {
    props: { worlds: [world], original: world, revision: 1, checking: false, missing: false },
  })
  const tabs = () => editor.findAll('[role="tab"]')
  const choices = () => tabs().at(-1)!.trigger('click')
  const options = () => tabs()[1]!.trigger('click')
  const toggle = (index: number, checked: boolean) =>
    editor.findAll('.world-content input')[index]!.setValue(checked)
  try {
    expect(tabs()).toHaveLength(2)
    await choices()
    await toggle(0, true)
    await options()
    expect(editor.find('input[type=checkbox]').exists()).toBe(true)
    expect(editor.find('input[type=range]').exists()).toBe(false)
    await choices()
    await toggle(1, true)
    await options()
    expect(tabs()).toHaveLength(3)
    expect(editor.find('input[type=checkbox]').exists()).toBe(true)
    expect(editor.find('input[type=range]').exists()).toBe(true)
    await choices()
    await toggle(0, false)
    await options()
    expect(editor.find('input[type=checkbox]').exists()).toBe(false)
    await editor.get('input[type=range]').setValue('67')
    expect(library()[0]!.settings?.[world.id]).toBeUndefined()
    await editor.trigger('submit')
    const draft = vi.mocked(configureWorld).mock.calls[0]![3]!
    expect(draft.entries[0]!.settings).toEqual({ [world.id]: { glow: 67 }, [other]: { glow: 7 } })
    expect(activeContent(world.id, draft.entries)).toMatchObject({ bloom: 0.67, mods: [] })
  } finally {
    editor.unmount()
  }
})

it('switches shader and package versions only within the edited world', () => {
  const a = mixed()
  const b: Entry = { files: mixed('next').files, worlds: [] }
  const next: Entry = { files: mixed('next', 2).files, worlds: [] }
  const entries = [a, b, next]
  choosePack(entries, world.id, a, 'mods', true)
  choosePack(entries, world.id, a, 'textures', true)
  choosePack(entries, world.id, b, 'textures', true)
  expect(a.textures).toEqual([other])
  expect(a.worlds).toEqual([other, world.id])
  expect(b.textures).toEqual([world.id])
  choosePack(entries, world.id, next, 'mods', true)
  expect(b.textures).toEqual([])
  expect(activeContent(world.id, entries).mods).toHaveLength(2)
  expect(activeContent(other, entries).bloom).toBe(0.07)
})

it('rolls back the library if publication fails and refuses stale drafts', async () => {
  vi.stubGlobal('navigator', { locks: { request: (_key: string, run: () => unknown) => run() } })
  const initial = JSON.stringify([mixed()])
  localStorage.setItem(libraryKey, initial)
  const entries = library()
  choosePack(entries, world.id, entries[0]!, 'textures', true)
  const publish = vi.fn(async () => {
    throw new Error('interrupted')
  })
  const save = () => publishWithPacks(world, empty(), { entries, initial }, publish)
  await expect(save()).rejects.toThrow('interrupted')
  expect(localStorage.getItem(libraryKey)).toBe(initial)
  localStorage.setItem(libraryKey, '[]')
  await expect(save()).rejects.toThrow('cv:worldChanged')
  expect(localStorage.getItem(libraryKey)).toBe('[]')
  expect(publish).toHaveBeenCalledOnce()
})
