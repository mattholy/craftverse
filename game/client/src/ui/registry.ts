import validate from 'virtual:cv-ui-schema'

export type Target = 'hud' | 'menu' | 'inventory' | 'container'
export type Group = 'backpack' | 'chest' | 'grid' | 'kiln'
type Text = () => string
interface Action {
  run: () => void
  enabled?: () => boolean
  expanded?: () => boolean
}

// Only the host creates these bindings. Each grant belongs to one package
// and one surface. No object paths, arbitrary events or Vue props cross it.
export interface Ports {
  labels: Record<string, Text>
  progress?: Record<string, () => number>
  slots?: Record<string, Group>
  actions?: Record<string, Action>
}
export interface Grant {
  owner: string
  targets: Partial<Record<Target, Ports>>
  required?: boolean
  replaceBackpack?: boolean
}
type Node =
  | { type: 'text'; label: string }
  | { type: 'progress'; label: string; bind: string }
  | { type: 'button'; label: string; action: string }
  | { type: 'slots'; bind: string; columns: number }
  | { type: 'icon'; pixels: string }

interface Definition {
  id: string
  target: Target
  replace?: string
  title: string
  children: Node[]
}

function port<T>(map: Record<string, T> | undefined, key: string): T {
  if (!map || !Object.hasOwn(map, key)) throw new Error('cv:uiDenied')
  return map[key]!
}

function bind(node: Node, ports: Ports, target: Target, current: () => boolean) {
  const type = node.type
  switch (type) {
    case 'icon':
      return { type, pixels: node.pixels }
    case 'text':
      return { type, label: port(ports.labels, node.label) }
    case 'progress': {
      const read = port(ports.progress, node.bind)
      return {
        type,
        label: port(ports.labels, node.label),
        value: () => {
          const n = read()
          return Number.isFinite(n) ? Math.max(0, Math.min(100, n)) : 0
        },
      }
    }
    case 'button': {
      if (target === 'hud') throw new Error('cv:uiDenied')
      const action = port(ports.actions, node.action)
      const enabled = () => current() && (action.enabled?.() ?? true)
      return {
        type,
        label: port(ports.labels, node.label),
        name: node.action,
        enabled,
        expanded: action.expanded,
        press: () => {
          if (enabled()) action.run()
        },
      }
    }
    case 'slots': {
      if (target !== 'inventory' && target !== 'container') throw new Error('cv:uiDenied')
      return { type, group: port(ports.slots, node.bind), columns: node.columns }
    }
  }
}

export type Widget = ReturnType<typeof bind>
export interface Panel {
  ui?: string
  id: string
  target: Target
  replace?: string
  role?: Group
  title: Text
  children: Widget[]
}

function parse(raw: string): { id?: string; panels: Definition[] } {
  if (raw.length > 32768 || new TextEncoder().encode(raw).length > 32768)
    throw new Error('cv:uiInvalid')
  let value
  try {
    value = JSON.parse(raw)
  } catch {
    throw new Error('cv:uiInvalid')
  }
  if (!validate(value)) throw new Error('cv:uiInvalid')
  return value
}

// Register a whole document or nothing. Disabling an override reveals its
// original panel in place. Rebuild per session so callbacks never cross worlds.
export class UiRegistry {
  private readonly required = new Set<string>()
  private readonly panels = new Map<string, Panel>()
  private readonly overrides = new Map<string, Panel>()

  register(raw: string, grant: Grant) {
    const { id: ui, panels: definitions } = parse(raw)
    if (ui && ui.split(':')[0] !== grant.owner) throw new Error('cv:uiDenied')
    if (ui && Array.from(this.panels.values()).some((panel) => panel.ui === ui))
      throw new Error('cv:uiConflict')
    if (this.panels.size + definitions.length > 32) throw new Error('cv:uiInvalid')
    const pending = new Map<string, Panel>()
    const replacements = new Set<string>()
    for (const { id, target, title, children, replace: legacyRole } of definitions) {
      // UI 1 only defines a replacement for the backpack role.
      const replace =
        legacyRole &&
        Array.from(this.panels.values()).find(
          (panel) => panel.role === 'backpack' && !panel.replace,
        )?.id
      if (legacyRole && !replace) throw new Error('cv:uiDenied')
      if (id.split(':')[0] !== grant.owner) throw new Error('cv:uiDenied')
      if (this.panels.has(id) || pending.has(id)) throw new Error('cv:uiConflict')
      const ports = port(grant.targets, target)
      const panel: Panel = {
        ui,
        id,
        target,
        replace,
        title: port(ports.labels, title),
        children: [],
      }
      // A queued click from a removed panel cannot target a new instance with the same ID.
      const current = () => this.panels.get(id) === panel && !this.overrides.has(id)
      const widgets = children.map((node) => bind(node, ports, target, current))
      const groups = widgets.flatMap((w) => (w.type === 'slots' ? [w.group] : []))
      if (new Set(groups).size !== groups.length) throw new Error('cv:uiConflict')
      if (replace) {
        if (
          !grant.replaceBackpack ||
          target !== 'inventory' ||
          this.panels.get(replace)?.target !== target ||
          groups.length !== 1 ||
          groups[0] !== 'backpack'
        )
          throw new Error('cv:uiDenied')
        if (this.overrides.has(replace) || replacements.has(replace))
          throw new Error('cv:uiConflict')
        replacements.add(replace)
      }
      if (grant.required || replace) panel.role = groups[0]
      panel.children = widgets
      pending.set(id, panel)
    }
    if (grant.required) this.required.add(grant.owner)
    for (const [id, panel] of pending) {
      this.panels.set(id, panel)
      if (panel.replace) this.overrides.set(panel.replace, panel)
    }
  }

  list(target: Target) {
    return Array.from(this.panels.values())
      .filter((panel) => panel.target === target && !panel.replace)
      .map((panel) => this.overrides.get(panel.id) ?? panel)
  }

  clear() {
    this.panels.clear()
    this.overrides.clear()
    this.required.clear()
  }

  remove(owner: string) {
    if (this.required.has(owner)) throw new Error('cv:uiDenied')
    for (const [id, panel] of this.panels) {
      if (id.split(':')[0] !== owner) continue
      this.panels.delete(id)
      if (panel.replace) this.overrides.delete(panel.replace)
    }
  }
}
