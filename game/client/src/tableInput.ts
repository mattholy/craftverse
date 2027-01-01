import { computed, onBeforeUnmount, onMounted, ref, watch, type Ref } from 'vue'
import type { BlockPanelView } from './BlockPanel.vue'
import { moveInventoryFocus } from './inventoryFocus'
import type { Stack } from './ui/host'

type Destination = ['grid' | 'backpack', number]
export type Address = Destination | ['output', number]
type Spread = { slots: Destination[]; right: boolean }
export type TableOperation =
  | { click: { slot: Address; right: boolean } }
  | { spread: Spread }
  | { quick: Address }
  | { hotbar: { from: Address; index: number } }
  | 'gather'
  | 'craft'
  | 'craft_all'

export function canTransfer(view: BlockPanelView) {
  return (
    typeof view.revision === 'number' &&
    (view.kind === 'storage' || (view.kind === 'processing' && typeof view.fuel === 'number'))
  )
}

function same(a: Address | undefined, b: Address) {
  return a?.[0] === b[0] && a[1] === b[1]
}

// Only a gesture and its visual preview live in the panel. The caller always
// sends addresses, never locally calculated stack sizes, to the session.
export function useTableInput(
  panel: Ref<HTMLElement | undefined>,
  table: () => BlockPanelView | undefined,
  send: (operation: TableOperation) => void,
) {
  const drag = ref<Spread & { start: Destination }>()
  const pointer = ref<{ x: number; y: number }>()
  function cancel() {
    drag.value = undefined
  }
  watch(() => table()?.revision, cancel)

  function read([group, i]: Destination) {
    const view = table()
    return group === 'grid' ? view?.slots[i] : view?.backpack[i]
  }
  function include(address: Address) {
    if (address[0] === 'output') return
    const d = drag.value
    const view = table()
    const held = view?.cursor
    if (!d || !held || d.slots.length >= held.count || d.slots.some((a) => same(a, address))) return
    const item = read(address)
    if (
      !item ||
      (item.item === held.item &&
        item.durability === held.durability &&
        view.cursorLimit &&
        item.count < view.cursorLimit)
    )
      d.slots.push(address)
  }
  const spread = computed(() => {
    const d = drag.value
    if (d && d.slots.length && (d.slots.length > 1 || !same(d.slots[0], d.start))) {
      return { right: d.right, slots: d.slots }
    }
    return undefined
  })
  const preview = computed(() => {
    const d = spread.value
    const view = table()
    const held = view?.cursor
    let left = held?.count ?? 0
    const cells = new Map<string, Stack>()
    if (d && held && view.cursorLimit) {
      const share = d.right ? 1 : Math.floor(left / d.slots.length)
      for (const address of d.slots) {
        const before = read(address)?.count ?? 0
        const count = Math.min(before + share, view.cursorLimit)
        cells.set(address.join(), { ...held, count })
        left -= count - before
      }
    }
    return { cells, left }
  })
  function down(e: MouseEvent, slot: Address) {
    if (!table() || (e.button !== 0 && e.button !== 2)) return
    point(e)
    const right = e.button === 2
    if (e.shiftKey) send({ quick: slot })
    else if (slot[0] === 'output' || !table()?.cursor) send({ click: { slot, right } })
    else if (!right && e.detail === 2) send('gather')
    else {
      drag.value = { start: slot, right, slots: [] }
      include(slot)
    }
  }
  function release(e: MouseEvent) {
    const d = drag.value
    if (!d || e.button !== (d.right ? 2 : 0)) return
    const batch = spread.value
    cancel()
    if (table()) send(batch ? { spread: batch } : { click: { slot: d.start, right: d.right } })
  }

  // Convert viewport coordinates to the atlas scale used by WorldSession.
  function position(x: number, y: number) {
    const root = panel.value!
    const box = root.getBoundingClientRect()
    if (!box.width || !root.offsetWidth) return
    const scale = box.width / root.offsetWidth
    pointer.value = {
      x: (x - box.left) / scale + (x + 23 * scale < window.innerWidth ? 5 : -23),
      y: (y - box.top) / scale + (y + 23 * scale < window.innerHeight ? 5 : -23),
    }
  }
  function point(e: MouseEvent) {
    if (table()?.cursor || e.type !== 'mousemove') position(e.clientX, e.clientY)
  }
  function focus(el: HTMLElement) {
    const box = el.getBoundingClientRect()
    position(box.right, box.top)
  }
  function activate(slot: Address, right: boolean, quick: boolean, el: HTMLElement) {
    if (!table()) return
    focus(el)
    send(quick ? { quick: slot } : { click: { slot, right } })
  }
  let lastInput: HTMLElement | undefined
  // The offset output is farther right than the first row of the backpack.
  // Keep lateral moves between the two columns of the processing area.
  function acrossMachine(root: HTMLElement, target: HTMLElement, code: string) {
    if (table()?.kind !== 'processing') return
    if (code === 'ArrowRight' && target.matches('.workspace button.slot')) {
      lastInput = target
      return root.querySelector<HTMLElement>('.output button.slot')
    }
    if (code === 'ArrowLeft' && target.matches('.output button.slot')) {
      return lastInput && root.contains(lastInput)
        ? lastInput
        : root.querySelector<HTMLElement>('.workspace button.slot')
    }
  }
  function key(e: KeyboardEvent) {
    const root = panel.value
    if (!root || !table() || e.defaultPrevented) return
    const target = e.target as HTMLElement
    if (e.code.startsWith('Arrow') && !(target instanceof HTMLInputElement && e.isTrusted)) {
      e.preventDefault()
      const device = acrossMachine(root, target, e.code)
      if (device) device.focus()
      else moveInventoryFocus(root, target, e.code)
      if (document.activeElement instanceof HTMLElement) focus(document.activeElement)
      return
    }
    if (target instanceof HTMLInputElement || e.repeat) return
    if (/^Digit[1-9]$/.test(e.code)) {
      const el = root.querySelector<HTMLElement>('button.slot:hover') ?? target
      if (el.matches('button.slot') && el.dataset.slot) {
        e.preventDefault()
        send({ hotbar: { from: JSON.parse(el.dataset.slot), index: Number(e.code.at(-1)) - 1 } })
      }
    } else if (
      target.matches('button.slot') &&
      target.dataset.slot &&
      (e.code === 'Space' || (e.code === 'Enter' && e.shiftKey))
    ) {
      e.preventDefault()
      activate(JSON.parse(target.dataset.slot), e.code === 'Space', e.shiftKey, target)
    }
  }
  const controller = new AbortController()
  onMounted(() => {
    const { signal } = controller
    window.addEventListener('mousemove', point, { signal })
    window.addEventListener('mouseup', release, { signal })
    window.addEventListener('blur', cancel, { signal })
  })
  onBeforeUnmount(() => controller.abort())
  return { preview, pointer, down, include, activate, key, focus, point }
}
