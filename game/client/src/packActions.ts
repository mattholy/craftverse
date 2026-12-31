import type { Ports } from './ui/registry'
export interface PackAction {
  id: string
  label: () => string
  intent: 'inventory' | 'hud'
}
export function readActions(
  owner: string,
  raw: string | undefined,
  labels: Ports['labels'],
): PackAction[] {
  if (!raw || raw.length > 4096) return []
  try {
    const data = JSON.parse(raw)
    if (data.format !== 1 || !Array.isArray(data.actions) || data.actions.length > 8) return []
    const ids = new Set<string>()
    const result: PackAction[] = []
    for (const item of data.actions) {
      const { id, label, intent } = item
      if (
        typeof id !== 'string' ||
        !id.startsWith(owner + ':') ||
        !/^[a-z][a-z0-9_]{0,47}$/.test(id.slice(owner.length + 1)) ||
        ids.has(id) ||
        typeof label !== 'string' ||
        !Object.hasOwn(labels, label) ||
        !['inventory', 'hud'].includes(intent)
      )
        return []
      ids.add(id)
      result.push({ id, label: labels[label]!, intent })
    }
    return result
  } catch {
    return []
  }
}
