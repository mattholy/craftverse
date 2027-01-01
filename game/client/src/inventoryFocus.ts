// Use the rendered grid: hotbar slots are reordered by CSS and packs may
// change the column count or put equipment, recipes and crafting side by side.
export function moveInventoryFocus(root: HTMLElement, current: HTMLElement, code: string) {
  const horizontal = code === 'ArrowLeft' || code === 'ArrowRight'
  const sign = code === 'ArrowRight' || code === 'ArrowDown' ? 1 : -1
  const origin = current.getBoundingClientRect()
  const x = origin.left + origin.width / 2
  const y = origin.top + origin.height / 2
  let nearest: HTMLElement | undefined
  let best = Infinity
  for (const el of root.querySelectorAll<HTMLElement>(
    'button:enabled, input:enabled:not([type=range])',
  )) {
    if (el === current) continue
    const rect = el.getBoundingClientRect()
    if (!rect.width || !rect.height) continue
    const dx = rect.left + rect.width / 2 - x
    const dy = rect.top + rect.height / 2 - y
    const forward = sign * (horizontal ? dx : dy)
    if (forward < 1) continue
    const offset = Math.abs(horizontal ? dy : dx)
    const score = forward + offset * 2
    if (score < best) {
      best = score
      nearest = el
    }
  }
  nearest?.focus()
}
