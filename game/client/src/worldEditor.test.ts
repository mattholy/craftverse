// @vitest-environment jsdom
import { mount } from '@vue/test-utils'
import { afterEach, expect, it, vi } from 'vitest'
import icon from '../../builtin/trail/icon.png?inline'
import WorldContent from './WorldContent.vue'
import type { PackEvent } from './ui/packLifecycle'
import CreateWorld from './CreateWorld.vue'
import { choosePack, chooseVersion, packChoices, publishWithPacks } from './worldEditor'
import { configureWorld, create } from './worlds'
import { empty } from './storage'
import * as packs from './ui/packs'
import {
  activeContent,
  activeResources,
  forgetContent,
  fromDocuments,
  library,
  libraryKey,
  manifest,
  type Entry,
} from './ui/packs'
import { resolveThemes } from './ui/theme'

vi.mock('./worlds', () => ({ configureWorld: vi.fn(), create: vi.fn() }))
const world = {
  id: crypto.randomUUID(),
  name: 'Hill',
  mode: 'creative' as const,
  seed: '42',
  night: false,
}
const other = crypto.randomUUID()
const mods = '[role="tab"][data-kind="mods"]'
const resources = '[role="tab"][data-kind="textures"]'
const modRow = '[data-kind="mods"] [data-package="test"]'
const resourceRow = '[data-kind="textures"] [data-package="test"]'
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
  const options = () => tabs()[3]!.trigger('click')
  try {
    expect(tabs()).toHaveLength(3)
    await editor.get(mods).trigger('click')
    expect(editor.get(modRow + ' img').attributes('src')).toContain('data:image/png;base64,')
    await editor.get(modRow + ' [data-action=add]').trigger('click')
    await options()
    expect(editor.find('input[type=checkbox]').exists()).toBe(true)
    expect(editor.find('input[type=range]').exists()).toBe(false)
    await editor.get(resources).trigger('click')
    await editor.get(resourceRow + ' [data-action=add]').trigger('click')
    await options()
    expect(tabs()).toHaveLength(4)
    expect(editor.find('input[type=checkbox]').exists()).toBe(true)
    expect(editor.find('input[type=range]').exists()).toBe(true)
    await editor.get(mods).trigger('click')
    await editor.get(modRow + ' [data-action=remove]').trigger('click')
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

it('keeps the first three tabs stable and reaches the last custom page with overflow', async () => {
  const entries = Array.from({ length: 8 }, (_, i) => {
    const entry = mixed('mod_' + i)
    entry.worlds.push(world.id)
    return entry
  })
  localStorage.setItem(libraryKey, JSON.stringify(entries))
  const editor = mount(CreateWorld, {
    attachTo: document.body,
    props: { worlds: [world], original: world, revision: 1, checking: false, missing: false },
  })
  try {
    const strip = editor.get('[role="tablist"]')
    const tabs = strip.findAll('[role="tab"]')
    expect(tabs.map((tab) => tab.attributes('data-kind'))).toEqual([
      'base',
      'mods',
      'textures',
      ...entries.map((_, i) => 'mod_' + i + '@1.0.0'),
    ])
    Object.defineProperty(strip.element, 'scrollWidth', { value: 1200 })
    await strip.trigger('wheel', { deltaY: 120 })
    expect(strip.element.scrollLeft).toBe(120)
    await strip.trigger('wheel', { deltaY: 100, ctrlKey: true })
    expect(strip.element.scrollLeft).toBe(120)
    await tabs[0]!.trigger('keydown', { key: 'End' })
    const last = tabs.at(-1)!
    expect(document.activeElement).toBe(last.element)
    expect(last.attributes('aria-selected')).toBe('true')
    expect(editor.get('[role="tabpanel"]').attributes('aria-labelledby')).toBe(
      last.attributes('id'),
    )
    await last.trigger('keydown', { key: 'Home' })
    expect(document.activeElement).toBe(tabs[0]!.element)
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

it('groups versions by ID, keeps the active selection and discards switches on cancel', async () => {
  const first = mixed('test', 2)
  first.worlds.push(world.id)
  first.textures!.push(world.id)
  first.settings![world.id] = { glow: 26 }
  const newer: Entry = {
    files: mixed('test', 10).files,
    worlds: [],
    settings: { [world.id]: { glow: 78 } },
  }
  const between: Entry = { files: mixed('between').files, worlds: [] }
  const initial = JSON.stringify([first, between, newer])
  localStorage.setItem(libraryKey, initial)
  const editor = mount(CreateWorld, {
    props: { worlds: [world], original: world, revision: 1, checking: false, missing: false },
  })
  const tabs = () => editor.findAll('[role="tab"]')
  try {
    await editor.get(mods).trigger('click')
    expect(editor.findAll(modRow)).toHaveLength(1)
    expect(editor.findAll(modRow + ' option').map((o) => o.text())).toEqual(['10.0.0', '2.0.0'])
    expect(editor.get<HTMLSelectElement>(modRow + ' select').element.value).toBe('2.0.0')
    await editor.get(resources).trigger('click')
    expect(editor.findAll(resourceRow)).toHaveLength(1)
    await editor.get(resourceRow + ' select').setValue('10.0.0')
    expect(editor.find(resourceRow + ' [data-action=remove]').exists()).toBe(true)
    await editor.get(mods).trigger('click')
    expect(editor.get<HTMLSelectElement>(modRow + ' select').element.value).toBe('10.0.0')
    expect(editor.find(modRow + ' [data-action=remove]').exists()).toBe(true)
    await tabs()[3]!.trigger('click')
    expect(editor.get<HTMLInputElement>('input[type=range]').element.value).toBe('78')
    await editor.get('input[type=range]').setValue('88')
    await editor.get(mods).trigger('click')
    await editor.get(modRow + ' select').setValue('2.0.0')
    await tabs()[3]!.trigger('click')
    expect(editor.get<HTMLInputElement>('input[type=range]').element.value).toBe('26')
    await editor.get('[data-back]').trigger('click')
    expect(editor.emitted('close')).toHaveLength(1)
    expect(configureWorld).not.toHaveBeenCalled()
    expect(localStorage.getItem(libraryKey)).toBe(initial)
  } finally {
    editor.unmount()
  }
})

it('starts new worlds on the latest version without enabling it and blocks incompatible switches', async () => {
  const first = mixed()
  const files = { ...first.files.source }
  const header = JSON.parse(files['manifest.cv.json']!)
  files['manifest.cv.json'] = JSON.stringify({ ...header, version: [2, 0, 0], type: ['resource'] })
  delete files['ui/panels.json']
  delete files['localization/zh-CN.json']
  const config = JSON.parse(files['ui/config.json']!)
  config.fields.shift()
  files['ui/config.json'] = JSON.stringify(config)
  const latest = { files: fromDocuments(files), worlds: [] }
  localStorage.setItem(libraryKey, JSON.stringify([latest, first]))
  vi.mocked(create).mockImplementation(async (next) => next)
  const editor = mount(CreateWorld, { props: { worlds: [], checking: false, missing: false } })
  const tabs = () => editor.findAll('[role="tab"]')
  try {
    await editor.get(resources).trigger('click')
    expect(editor.get<HTMLSelectElement>(resourceRow + ' select').element.value).toBe('2.0.0')
    await editor.get(mods).trigger('click')
    expect(editor.get<HTMLButtonElement>(modRow + ' [data-action=add]').element.disabled).toBe(true)
    await editor.get(modRow + ' select').setValue('1.0.0')
    await tabs()[0]!.trigger('click')
    await editor.get(mods).trigger('click')
    expect(tabs()).toHaveLength(3)
    expect(editor.get<HTMLButtonElement>(modRow + ' [data-action=add]').element.disabled).toBe(
      false,
    )
    await editor.get(modRow + ' [data-action=add]').trigger('click')
    await editor.get(resources).trigger('click')
    expect(editor.get<HTMLOptionElement>(resourceRow + ' option').element.disabled).toBe(true)
    await editor.get(resourceRow + ' [data-action=add]').trigger('click')
    await editor.get(mods).trigger('click')
    await editor.get(modRow + ' [data-action=remove]').trigger('click')
    await editor.get(resources).trigger('click')
    await editor.get(resourceRow + ' select').setValue('2.0.0')
    await editor.trigger('submit')
    const [created, draft] = vi.mocked(create).mock.calls[0]!
    const selection = activeContent(created.id, draft!.entries)
    expect(selection).toMatchObject({ mods: [], bloom: 0.45 })
    expect(draft!.entries[0]!.worlds).toEqual([created.id])
    expect(activeContent(other, draft!.entries).bloom).toBe(0.07)
    const previous = packChoices(draft!.entries, other)[0]!
    chooseVersion(draft!.entries, other, previous, '2.0.0')
    expect(activeContent(other, draft!.entries).mods).toHaveLength(1)
  } finally {
    editor.unmount()
  }
})

function theme(id: string, surface: string, version = 1): Entry {
  const files = fromDocuments({
    'manifest.cv.json': JSON.stringify({
      format: 1,
      id,
      version: [version, 0, 0],
      type: ['resource'],
      resources: ['theme'],
      short_desc: id,
      icon: 'assets/icon.png',
    }),
    'assets/icon.png': icon.split(',')[1]!,
    'resources/ui/theme.json': JSON.stringify({ format: 1, tokens: { surface } }),
  })
  return { files, worlds: version === 1 ? [world.id, other] : [] }
}

it('moves resources in the draft, pins the base, and preserves priority across revision switches', async () => {
  const initial = JSON.stringify([
    theme('sky', '#16334a'),
    theme('sand', '#473725'),
    theme('sky', '#172945', 2),
  ])
  localStorage.setItem(libraryKey, initial)
  const editor = mount(CreateWorld, {
    attachTo: document.body,
    props: { worlds: [world], original: world, revision: 1, checking: false, missing: false },
  })
  const list = () =>
    editor.findAll('[data-side=active] [data-package]').map((row) => row.attributes('data-package'))
  const sky = '[data-package=sky] '
  try {
    await editor.get(resources).trigger('click')
    expect(list()).toEqual(['sand', 'sky'])
    expect(editor.find('[data-side=active] [data-builtin]').exists()).toBe(true)
    expect(editor.find('[data-builtin] button').exists()).toBe(false)
    expect(editor.get<HTMLButtonElement>(sky + '[data-action=down]').element.disabled).toBe(true)
    await editor.get(sky + 'select').setValue('2.0.0')
    expect(list()).toEqual(['sand', 'sky'])
    await editor.get(sky + '[data-action=up]').trigger('click')
    expect(list()).toEqual(['sky', 'sand'])
    expect(editor.get<HTMLButtonElement>(sky + '[data-action=up]').element.disabled).toBe(true)
    expect(document.activeElement).toBe(editor.get(sky + '[data-action=down]').element)
    await editor.get(sky + '[data-action=down]').trigger('click')
    expect(list()).toEqual(['sand', 'sky'])
    await editor.get(sky + '[data-action=remove]').trigger('click')
    expect(list()).toEqual(['sand'])
    expect(document.activeElement).toBe(editor.get(sky + '[data-action=add]').element)
    await editor.get('[data-side=available] ' + sky + '[data-action=add]').trigger('click')
    expect(list()).toEqual(['sky', 'sand'])
    await editor.get('[data-back]').trigger('click')
    expect(configureWorld).not.toHaveBeenCalled()
    expect(localStorage.getItem(libraryKey)).toBe(initial)
  } finally {
    editor.unmount()
  }
})

it('commits resource order for only one world, applies it on reload and emits no lifecycle event', async () => {
  vi.stubGlobal('navigator', { locks: { request: (_key: string, run: () => unknown) => run() } })
  const initial = JSON.stringify([theme('sky', '#16334a'), theme('sand', '#473725')])
  localStorage.setItem(libraryKey, initial)
  const editor = mount(CreateWorld, {
    props: { worlds: [world], original: world, revision: 1, checking: false, missing: false },
  })
  const notify = vi.fn()
  window.addEventListener('cv-pack-lifecycle', notify)
  const surface = (id: string) =>
    resolveThemes(activeContent(id, library()).themes).style['--cv-surface']
  try {
    await editor.get(resources).trigger('click')
    await editor.get('[data-package=sand] [data-action=down]').trigger('click')
    await editor.trigger('submit')
    const draft = vi.mocked(configureWorld).mock.calls[0]![3]!
    expect(surface(world.id)).toBe('#473725')
    await publishWithPacks(world, empty(), draft, async () => {})
    expect(notify).not.toHaveBeenCalled()
    expect(library().map(({ files }) => manifest(files).id)).toEqual(['sky', 'sand'])
    expect(activeResources(library(), world.id).map(({ files }) => manifest(files).id)).toEqual([
      'sky',
      'sand',
    ])
    expect(surface(world.id)).toBe('#16334a')
    expect(surface(other)).toBe('#473725')
    await forgetContent(world.id)
    expect(library().every((entry) => !Object.hasOwn(entry.resourceOrder ?? {}, world.id))).toBe(
      true,
    )
    expect(surface(other)).toBe('#473725')
  } finally {
    window.removeEventListener('cv-pack-lifecycle', notify)
    editor.unmount()
  }
})

it('rejects invalid ranks and ranks left on inactive resources', () => {
  for (const resourceOrder of [{ [world.id]: -1 }, { [world.id]: '1' }, { missing: 1 }]) {
    localStorage.setItem(
      libraryKey,
      JSON.stringify([{ ...theme('sky', '#16334a'), resourceOrder }]),
    )
    expect(() => library()).toThrow('cv:uiInvalid')
  }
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
  const notify = vi.fn()
  window.addEventListener('cv-pack-lifecycle', notify)
  try {
    await expect(save()).rejects.toThrow('interrupted')
    expect(localStorage.getItem(libraryKey)).toBe(initial)
    localStorage.setItem(libraryKey, '[]')
    await expect(save()).rejects.toThrow('cv:worldChanged')
    expect(localStorage.getItem(libraryKey)).toBe('[]')
    expect(publish).toHaveBeenCalledOnce()
    expect(notify).not.toHaveBeenCalled()
  } finally {
    window.removeEventListener('cv-pack-lifecycle', notify)
  }
})

it('notifies only after the committed change and keeps config-only saves silent', async () => {
  vi.stubGlobal('navigator', { locks: { request: (_key: string, run: () => unknown) => run() } })
  localStorage.setItem(
    libraryKey,
    JSON.stringify([mixed(), { files: mixed('test', 2).files, worlds: [] }]),
  )
  const events: PackEvent[] = []
  const notify = (event: Event) => events.push((event as CustomEvent<PackEvent>).detail)
  window.addEventListener('cv-pack-lifecycle', notify)
  const edit = async (change: (items: Entry[]) => void) => {
    const entries = library()
    const initial = JSON.stringify(entries)
    const count = events.length
    change(entries)
    await publishWithPacks(world, empty(), { entries, initial }, async () => {
      expect(events).toHaveLength(count)
    })
    return events.slice(count)
  }
  try {
    const glow = { world: world.id, id: 'test', kind: 'shader', version: '1.0.0' }
    expect(await edit((items) => choosePack(items, world.id, items[0]!, 'textures', true))).toEqual(
      [{ ...glow, event: 'on_init' }],
    )
    expect(
      await edit((items) => {
        items[0]!.settings![world.id] = { glow: 53 }
        choosePack(items, world.id, items[0]!, 'textures', false)
        choosePack(items, world.id, items[0]!, 'textures', true)
      }),
    ).toEqual([])
    expect(
      await edit((items) =>
        chooseVersion(items, world.id, packChoices(items, world.id)[0]!, '2.0.0'),
      ),
    ).toEqual([{ ...glow, version: '2.0.0', previous: '1.0.0', event: 'on_update' }])
    expect(
      await edit((items) => choosePack(items, world.id, items[1]!, 'textures', false)),
    ).toEqual([{ ...glow, version: '2.0.0', event: 'on_uninstall' }])
    expect(activeContent(other, library()).bloom).toBe(0.07)
  } finally {
    window.removeEventListener('cv-pack-lifecycle', notify)
  }
})

it('resolves a full page of settings only for the selected mod', async () => {
  const entries = Array.from({ length: 20 }, (_, index) => {
    const entry = mixed('panel_' + index)
    entry.worlds.push(world.id)
    return entry
  })
  // Exercise the view at the 16-field schema limit independently of how many
  // unique targets the current host exposes to a real package.
  const controls = vi.spyOn(packs, 'fields').mockReturnValue(
    Array.from({ length: 16 }, (_, index) => ({
      key: 'field_' + index,
      label: { 'zh-CN': '设置 ' + index, 'en-US': 'Setting ' + index },
      type: 'integer' as const,
      default: 0,
      target: 'backpack.columns' as const,
    })),
  )
  const read = vi
    .spyOn(packs, 'values')
    .mockImplementation((entry) =>
      Object.fromEntries(
        Array.from({ length: 16 }, (_, i) => ['field_' + i, entry === entries[0] ? i : i + 1]),
      ),
    )
  const paused = mount(WorldContent, { props: { world: world.id, entries } })
  try {
    expect(read).toHaveBeenCalledTimes(1)
    expect(paused.findAll('dt')).toHaveLength(16)
    expect(paused.get('dd:last-child').text()).toBe('15')
    await paused.get('[data-id="panel_19"]').trigger('click')
    expect(read).toHaveBeenCalledTimes(2)
    expect(paused.findAll('dt')).toHaveLength(16)
    expect(paused.get('dd:last-child').text()).toBe('16')
  } finally {
    paused.unmount()
    controls.mockRestore()
    read.mockRestore()
  }
})

it('reads the active part of a mixed package without exposing any mutation control', async () => {
  const entry = mixed()
  entry.textures!.push(world.id)
  entry.settings![world.id] = { glow: 63, meter: false }
  const sky = theme('sky', '#16334a')
  entry.resourceOrder = { [world.id]: 0 }
  sky.resourceOrder = { [world.id]: 1 }
  const paused = mount(WorldContent, { props: { world: world.id, entries: [entry, sky] } })
  try {
    const rows = paused.findAll('[role="option"]')
    expect(rows.map((row) => row.attributes('data-id'))).toEqual(['test', 'sky', ''])
    expect(rows[0]!.get('img').attributes('src')).toContain('data:image/png;base64,')
    expect(paused.get('dd').text()).toBe('63')
    expect(paused.findAll('dt')).toHaveLength(1)
    expect(
      paused.get('article').find('input, button, select, textarea, [contenteditable]').exists(),
    ).toBe(false)
    await rows[1]!.trigger('click')
    expect(paused.get('article').attributes('data-package')).toBe('sky')
    expect(paused.find('dt').exists()).toBe(false)
    await paused.get('[data-kind="mods"]').trigger('click')
    expect(paused.find('[data-package]').exists()).toBe(false)
    expect(paused.findAll('[role="option"]')).toHaveLength(0)
  } finally {
    paused.unmount()
  }
})
