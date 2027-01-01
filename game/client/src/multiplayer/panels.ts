import type { BlockPanelView } from '../BlockPanel.vue'
import { contentName } from '../contentId'
import type { Recipe, Stack } from '../ui/host'

export type GuestPanel = BlockPanelView & { recipes?: Recipe[] }

const uint = (n: number, max = 65535) => Number.isInteger(n) && n >= 0 && n <= max
const item = (id: string) => !!contentName(id, 'item')

function stack(s: Stack) {
  return (
    item(s?.item) &&
    uint(s.count) &&
    s.count > 0 &&
    (s.durability === undefined || uint(s.durability))
  )
}

const slot = (s: Stack | null) => s === null || stack(s)
export const slots = (v: (Stack | null)[], max = 256) =>
  Array.isArray(v) && v.length <= max && v.every(slot)

export const palette = (v: string[]) =>
  Array.isArray(v) && v.length <= 4096 && v.every(item) && JSON.stringify(v).length <= 65536

function recipe(r: Recipe) {
  return (
    contentName(r?.id, 'recipe') &&
    stack(r.output) &&
    typeof r.available === 'boolean' &&
    ['building', 'equipment', 'misc'].includes(r.category) &&
    Array.isArray(r.inputs) &&
    r.inputs.length === 9 &&
    r.inputs.every(
      (i) =>
        i === null ||
        (uint(i?.count) &&
          i.count > 0 &&
          Array.isArray(i.items) &&
          i.items.length > 0 &&
          i.items.length <= 4096 &&
          i.items.every(item)),
    )
  )
}

// Validate the entire snapshot before publishing any inventory, book or cursor.
export function validPanel(v: GuestPanel, creative: boolean) {
  if (
    !contentName(v.block, 'block') ||
    !slots(v.backpack) ||
    !v.backpack.length ||
    !slots(v.slots, 54) ||
    !v.slots.length ||
    !slot(v.output) ||
    !uint(v.progress, 100) ||
    (v.fuel != null && !uint(v.fuel, 100)) ||
    (v.cursor != null && !stack(v.cursor)) ||
    (v.cursorLimit !== undefined && !uint(v.cursorLimit)) ||
    (v.revision != null && (!Number.isSafeInteger(v.revision) || v.revision < 1)) ||
    (v.revision == null && v.cursor != null) ||
    (creative && v.revision != null)
  )
    return false
  if (v.kind === 'crafting') {
    return (
      v.slots.length === 9 &&
      v.fuel == null &&
      (v.recipes === undefined ||
        (v.revision != null &&
          Array.isArray(v.recipes) &&
          v.recipes.length <= 512 &&
          v.recipes.every(recipe) &&
          new TextEncoder().encode(JSON.stringify(v.recipes)).length <= 128 * 1024))
    )
  }
  if (v.recipes !== undefined) return false
  if (v.kind === 'storage') return v.output == null && v.fuel == null
  return v.kind === 'processing' && (v.fuel == null ? v.slots.length <= 4 : v.slots.length === 2)
}
