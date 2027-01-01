import { it, expect, vi } from 'vitest'
import { UiRegistry, type Grant } from './registry'

const slots = { type: 'slots', bind: 'bag', columns: 6 }
const base = {
  id: 'craftverse:panel:backpack',
  target: 'inventory',
  title: 'name',
  children: [slots],
}
const doc = (...panels: unknown[]) => JSON.stringify({ format: 1, panels })
const grant = (owner: string): Grant => ({
  owner,
  targets: { inventory: { labels: { name: () => owner }, slots: { bag: 'backpack' } } },
})
const override = { ...base, id: 'coast:panel:pocket', replace: base.id }

it('checks package scope, host authority and conflicts before exposing a replacement', () => {
  const r = new UiRegistry()
  r.register(doc(base), { ...grant('craftverse'), required: true })
  expect(() => r.register(doc(override), grant('coast'))).toThrow('cv:uiDenied')
  const allowed = { ...grant('coast'), replaceBackpack: true }
  expect(() =>
    r.register(doc({ ...override, children: [{ type: 'text', label: 'name' }] }), allowed),
  ).toThrow('cv:uiDenied')
  r.register(doc(override), allowed)
  expect(r.list('inventory').map((p) => p.title())).toEqual(['coast'])
  expect(() =>
    r.register(doc({ ...override, id: 'dune:panel:other' }), {
      ...grant('dune'),
      replaceBackpack: true,
    }),
  ).toThrow('cv:uiConflict')
  r.remove('coast')
  expect(r.list('inventory').map((p) => p.id)).toEqual([base.id])
  expect(() => r.remove('craftverse')).toThrow()
})

it('rejects markup, extra fields, invalid points, excessive UI and ungranted ports atomically', () => {
  const r = new UiRegistry()
  const panel = { ...base, id: 'coast:panel:one' }
  for (const bad of [
    { target: 'identity' },
    { target: 'menu' },
    { id: 'other:panel:one' },
    { id: 'coast:one' },
    { id: 'coast:action:one' },
    { id: panel.id },
    { title: 'constructor' },
    { children: [{ type: 'html', html: '<b>' }] },
    { children: [{ ...slots, style: 'position:fixed' }] },
    { children: [{ ...slots, bind: 'private' }] },
    { children: [{ ...slots, columns: 10 }] },
    { children: [{ type: 'button', label: 'name', action: 'save' }] },
    { children: [{ type: 'text', label: 'user.secret' }] },
    { children: [slots, slots] },
    { children: Array(13).fill(slots) },
    { replace: 'craftverse:panel:identity' },
  ]) {
    expect(() =>
      r.register(doc(panel, { ...panel, id: 'coast:panel:two', ...bad }), grant('coast')),
    ).toThrow()
    expect(r.list('inventory')).toHaveLength(0)
  }
  for (const raw of ['{', doc(panel) + ' '.repeat(32768), doc(...Array(9).fill(panel))]) {
    expect(() => r.register(raw, grant('coast'))).toThrow('cv:uiInvalid')
  }
})

it('reads live data and checks action availability again at dispatch', () => {
  let value = 140
  const run = vi.fn()
  const ports = {
    labels: { name: () => String(value) },
    progress: { amount: () => value },
    actions: { take: { run, enabled: () => value > 0 } },
  }
  const panel = {
    ...base,
    id: 'coast:panel:meter',
    target: 'container',
    children: [
      { type: 'progress', label: 'name', bind: 'amount' },
      { type: 'button', label: 'name', action: 'take' },
    ],
  }
  const r = new UiRegistry()
  r.register(doc(panel), { owner: 'coast', targets: { container: ports } })
  const [meter, button] = r.list('container')[0]!.children
  expect(meter?.type === 'progress' && meter.value()).toBe(100)
  if (button?.type !== 'button') throw new Error()
  button.press()
  value = 0
  button.press()
  expect(run).toHaveBeenCalledTimes(1)
  expect(button.label()).toBe('0')
  value = 1
  r.remove('coast')
  r.register(doc(panel), { owner: 'coast', targets: { container: ports } })
  button.press()
  expect(run).toHaveBeenCalledTimes(1)
  expect(() =>
    r.register(doc({ ...panel, id: 'coast:panel:bad', target: 'hud' }), {
      owner: 'coast',
      targets: { hud: ports },
    }),
  ).toThrow('cv:uiDenied')
})

it('grants required roles independently of namespace and releases them on close', () => {
  const r = new UiRegistry()
  r.register(doc(base), grant('craftverse'))
  expect(r.list('inventory')[0]!.role).toBeUndefined()
  r.remove('craftverse')
  const root = { ...base, id: 'isle:panel:satchel' }
  r.register(doc(root), { ...grant('isle'), required: true })
  expect(() => r.remove('isle')).toThrow('cv:uiDenied')
  r.register(doc(override), { ...grant('coast'), replaceBackpack: true })
  expect(r.list('inventory')[0]!.id).toBe(override.id)
  r.clear()
  expect(r.list('inventory')).toEqual([])
})

it('owns a globally named UI separately from its panels and releases both on uninstall', () => {
  const r = new UiRegistry()
  const ui = 'my-pack:ui:backpack'
  const surface = (id: string, name: string) =>
    JSON.stringify({ format: 1, id, panels: [{ ...base, id: 'my-pack:panel:' + name }] })
  const owner = grant('my-pack')
  expect(() => r.register(surface('other:ui:backpack', 'first'), owner)).toThrow('cv:uiDenied')
  expect(() => r.register(surface('my-pack:panel:backpack', 'first'), owner)).toThrow(
    'cv:uiInvalid',
  )
  r.register(surface(ui, 'first'), owner)
  expect(() => r.register(surface(ui, 'second'), owner)).toThrow('cv:uiConflict')
  expect(r.list('inventory').map((p) => [p.ui, p.id])).toEqual([[ui, 'my-pack:panel:first']])
  r.remove('my-pack')
  expect(r.list('inventory')).toHaveLength(0)
  r.register(surface(ui, 'second'), owner)
  expect(r.list('inventory')[0]?.ui).toBe(ui)
})
