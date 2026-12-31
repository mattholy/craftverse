import { expect, it, vi } from 'vitest'
import { createUi } from './host'

// Supply the old document, keeping production validation, grants and dispatch intact.
vi.mock(
  '../../../content/ui.json?raw',
  async () => import('../../../../tests/fixtures/workshop-ui-v1.json?raw'),
)

it('retains the UI 1 workshop bindings and reversible Trail override', () => {
  const ui = createUi(true)
  expect(ui.problem).toBeUndefined()
  const { registry } = ui
  expect(registry.list('inventory').map((panel) => panel.id)).toEqual([
    'trail:pack',
    'craftverse:chest',
    'craftverse:grid',
  ])
  registry.remove('trail')
  const panels = [...registry.list('inventory'), ...registry.list('container')]
  expect(panels.map((p) => p.id)).toEqual([
    'craftverse:backpack',
    'craftverse:chest',
    'craftverse:grid',
    'craftverse:kiln',
  ])
  const widgets = panels.flatMap((panel) => panel.children)
  expect(widgets.flatMap((w) => (w.type === 'slots' ? [[w.group, w.columns]] : []))).toEqual([
    ['backpack', 6],
    ['chest', 6],
    ['grid', 2],
    ['kiln', 2],
  ])
  expect(widgets.flatMap((w) => (w.type === 'button' ? [w.name] : []))).toEqual([
    'craft',
    'recipes',
    'collect',
  ])
})
