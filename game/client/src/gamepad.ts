import { onMounted, onBeforeUnmount, ref, type Ref } from 'vue'
import type { Settings } from './settings'

function topDialog() {
  return Array.from(document.querySelectorAll('dialog[open]')).at(-1)
}
function navigate(step: number, horizontal: boolean, activate: boolean) {
  const root = topDialog() ?? document.querySelector('.session,main')
  if (!root) return
  const widgets = Array.from(
    root.querySelectorAll<HTMLElement>(
      ':is(button:enabled, a[href], select:enabled, input:enabled)',
    ),
  ).filter((el) => el.getClientRects().length)
  const current = document.activeElement as HTMLElement
  const index = widgets.indexOf(current)
  if (index < 0) {
    // Start on Resume in pause, or the first control (including sliders) in settings.
    const first =
      widgets.find((el) => el.matches('.session > .resume, .config .entries *')) ??
      widgets.find((el) => el.matches('.shelf button:not(.quiet),.session button')) ??
      widgets[0]
    first?.focus()
    if (activate) first?.click()
    return
  }
  if (activate) {
    current.click()
    return
  }
  if (horizontal && current instanceof HTMLSelectElement) {
    const next = current.selectedIndex + step
    if (current.options[next] && !current.options[next].disabled) current.selectedIndex = next
    current.dispatchEvent(new Event('change', { bubbles: true }))
  } else if (horizontal && current instanceof HTMLInputElement && current.type === 'range') {
    current.stepUp(step)
    current.dispatchEvent(new Event('input', { bubbles: true }))
  } else widgets[(index + step + widgets.length) % widgets.length]?.focus()
}

export function useGamepad(settings: Ref<Settings>) {
  const usingPad = ref(false)
  const life = new AbortController()
  let frame = 0
  // A held stick must not swallow a new pause or confirm press.
  let held = 0
  let packageButtons = 0
  let index: number | undefined
  function reset() {
    usingPad.value = false
    packageButtons = 65535
    held = 63
    index = undefined
  }
  function poll() {
    frame = requestAnimationFrame(poll)
    if (document.hidden || !document.hasFocus()) return
    let pad
    try {
      pad = navigator.getGamepads?.().find((p) => p?.connected && p.mapping === 'standard')
    } catch {
      return
    }
    if (!pad) {
      if (index !== undefined) reset()
      return
    }
    if (index !== undefined && pad.index !== index) reset()
    index = pad.index
    const down = (i: number) => pad.buttons[i]?.pressed
    const threshold = Math.max(0.5, settings.value.deadzone / 100)
    const direction = (axis: number) => (Math.abs(axis) > threshold ? Math.sign(axis) : 0)
    const vertical = down(12) ? -1 : down(13) ? 1 : direction(pad.axes[1] ?? 0)
    const horizontal = down(14) ? -1 : down(15) ? 1 : direction(pad.axes[0] ?? 0)
    const { confirm } = settings.value
    const buttons = (down(0) ? 1 : 0) | (down(1) ? 2 : 0) | (down(9) ? 4 : 0)
    const active =
      buttons | (vertical || horizontal ? 8 : 0) | (down(2) ? 16 : 0) | (down(3) ? 32 : 0)
    const extra = [8, 11, 12, 13, 14, 15].reduce((mask, i) => mask | (down(i) ? 1 << i : 0), 0)
    const edge = extra & ~packageButtons
    packageButtons = extra
    if (edge && !(buttons & 6) && document.querySelector('.session[data-paused="false"]')) {
      const action = new CustomEvent('cv-pad', {
        detail: String(31 - Math.clz32(edge)),
        cancelable: true,
      })
      if (!window.dispatchEvent(action)) {
        held = active
        usingPad.value = true
        return
      }
    }
    const pressed = active & ~held
    held = active
    if (!pressed) {
      if (
        pad.buttons.some((b) => b.pressed) ||
        pad.axes.some((axis) => Math.abs(axis) > settings.value.deadzone / 100)
      )
        usingPad.value = true
      return
    }
    usingPad.value = true
    if (pressed & (4 | (1 << (1 - confirm)))) {
      const cancel = topDialog()?.querySelector<HTMLElement>('[data-back]')
      if (cancel) cancel.click()
      else if (document.querySelector('dialog[open]')) location.hash = '/'
      else if (document.querySelector('.session:not(.configuring)'))
        window.dispatchEvent(new Event('cv-pause'))
      else document.querySelector<HTMLElement>('[data-back]')?.click()
    } else if (!document.querySelector('.session[data-stage="playing"][data-paused="false"]')) {
      const slot = document.querySelector<HTMLElement>('.inventory [data-slot]:focus')
      if (slot && pressed & 48) {
        slot.dispatchEvent(
          new MouseEvent(pressed & 32 ? 'click' : 'contextmenu', {
            shiftKey: !!(pressed & 32),
            bubbles: true,
          }),
        )
        return
      }
      if (!(pressed & (8 | (1 << confirm)))) return
      const current = document.querySelector<HTMLElement>('.inventory :focus')
      if (current && vertical && !(pressed & (1 << confirm))) {
        current.dispatchEvent(
          new KeyboardEvent('keydown', {
            code: vertical > 0 ? 'ArrowDown' : 'ArrowUp',
            bubbles: true,
          }),
        )
        return
      }
      navigate(vertical || horizontal, !!horizontal, !!(pressed & (1 << confirm)))
    }
  }
  onMounted(() => {
    const options = { signal: life.signal }
    const desktop = () => {
      usingPad.value = false
    }
    window.addEventListener('keydown', desktop, options)
    window.addEventListener('pointerdown', desktop, options)
    window.addEventListener('pointermove', desktop, options)
    window.addEventListener('blur', reset, options)
    window.addEventListener('gamepaddisconnected', reset, options)
    frame = requestAnimationFrame(poll)
  })
  onBeforeUnmount(() => {
    life.abort()
    cancelAnimationFrame(frame)
  })
  return usingPad
}
