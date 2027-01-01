export const contentKinds = [
  'world',
  'item',
  'block',
  'entity',
  'structure',
  'structure_segment',
  'particle',
  'dimension',
  'template',
  'biome',
  'vegetation',
  'resource',
  'save',
  'tag',
  'recipe',
  'station',
  'process',
  'start',
  'tool_kind',
  'fence_group',
  'loot_table',
  'attribute',
  'effect',
  'setting',
  'ui',
  'panel',
  'action',
  'sound',
  'hint',
  'permission',
] as const
export type ContentKind = (typeof contentKinds)[number]

// Match the host's package:type:name IDs at browser input boundaries. The
// caller selects the expected type before looking up a name or a resource.
export function contentName(id: unknown, type: ContentKind, owner?: string): string | undefined {
  if (typeof id !== 'string' || !contentKinds.includes(type)) return
  const parts = /^([a-z0-9_-]{1,64}):([a-z_]+):([a-z0-9_-]+)$/.exec(id)
  if (!parts || parts[2] !== type || (owner !== undefined && owner !== parts[1])) return
  const name = parts[3]!
  if (type === 'permission' ? name.length > 64 : !/^[a-z][a-z0-9_]*$/.test(name)) return
  if ((type === 'action' || type === 'sound') && name.length > 48) return
  if ((type === 'item' || type === 'fence_group') && name.length > 64) return
  return name
}

export function isPackageId(value: unknown): value is string {
  return typeof value === 'string' && /^[a-z0-9_-]{1,64}$/.test(value)
}
