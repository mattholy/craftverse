import { controllerKey } from './padIcons'
import { onMounted, onBeforeUnmount, ref, provide, shallowRef, type Ref } from 'vue'
import type { Settings } from './settings'

function topDialog() {
  return Array.from(document.querySelectorAll('dialog[open]')).at(-1)
}

function navigate(step: number, horizontal: boolean, activate: boolean) {
  const root = topDialog() ?? document.querySelector('.session,main')
  if (!root) return
  const current = document.activeElement as HTMLElement
  const widgets = Array.from(
    root.querySelectorAll<HTMLElement>(
      ':is(button:enabled, a[href], select:enabled, input:enabled, [data-pad-scroll][tabindex="0"])',
    ),
  ).filter((el) => {
    return (
      el.getClientRects().length &&
      (el === current || !el.hasAttribute('data-pad-scroll') || el.scrollHeight > el.clientHeight)
    )
  })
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
  // Go directly between the active row and its detail pane, even in long lists.
  const panes = current.closest('[data-pad-panes]')
  if (panes && horizontal) {
    const target = panes.querySelector<HTMLElement>(
      step > 0 ? '[data-pad-scroll]' : '[role=option][aria-selected=true]',
    )
    if (
      target &&
      (step > 0 ? current.matches('[role=option]') : current.hasAttribute('data-pad-scroll'))
    ) {
      target.focus()
      return
    }
  }
  if (!horizontal && current.hasAttribute('data-pad-scroll')) {
    const limit = current.scrollHeight - current.clientHeight
    if (step > 0 ? current.scrollTop < limit - 1 : current.scrollTop > 1) {
      current.scrollTop += step * Math.round(current.clientHeight * 0.7)
      return
    }
    if (step < 0 && panes) {
      panes.querySelector<HTMLElement>('[role=option][aria-selected=true]')?.focus()
      return
    }
  }
  if (horizontal && current instanceof HTMLSelectElement) {
    let next = current.selectedIndex + step
    while (current.options[next]?.disabled) next += step
    if (!current.options[next]) return
    current.selectedIndex = next
    current.dispatchEvent(new Event('change', { bubbles: true }))
  } else if (horizontal && current instanceof HTMLInputElement && current.type === 'range') {
    current.stepUp(step)
    current.dispatchEvent(new Event('input', { bubbles: true }))
  } else {
    const next = widgets[(index + step + widgets.length) % widgets.length]
    if (next?.hasAttribute('data-pad-scroll')) {
      next.focus({ preventScroll: true })
      next.scrollTop = step > 0 ? 0 : next.scrollHeight
    } else next?.focus()
  }
}

export function useGamepad(settings: Ref<Settings>) {
  const usingPad = ref(false)
  const life = new AbortController()
  let frame = 0
  // A held stick must not swallow a new pause or confirm press.
  let held = 0
  let lastDirection = ''
  let repeatAt = 0
  // Use the same physical device for navigation, gameplay and glyphs.
  const controller = shallowRef<Gamepad>()
  provide(controllerKey, controller)
  function reset() {
    usingPad.value = false
    held = 0xffff
    lastDirection = ''
    controller.value = undefined
  }
  function poll(now: number) {
    frame = requestAnimationFrame(poll)
    if (document.hidden || !document.hasFocus()) return
    let pads
    try {
      pads = navigator.getGamepads?.() ?? []
    } catch {
      if (controller.value) reset()
      return
    }
    const current = controller.value
    const thresholdAxis = settings.value.deadzone / 100
    const inUse = (pad: Gamepad) =>
      pad.buttons.some((b) => b.pressed) || pad.axes.some((axis) => Math.abs(axis) > thresholdAxis)
    let first, prior, moving
    for (const candidate of pads) {
      if (!candidate?.connected || candidate.mapping !== 'standard') continue
      first ??= candidate
      if (candidate.index === current?.index) prior = candidate
      if (inUse(candidate) && (!moving || candidate === prior)) moving = candidate
    }
    const pad = moving ?? prior ?? first
    if (current && (!prior || current.id !== prior.id)) reset()
    if (!pad) return
    controller.value = pad
    const down = (i: number) => pad.buttons[i]?.pressed
    const threshold = Math.max(0.5, settings.value.deadzone / 100)
    const direction = (axis: number) => (Math.abs(axis) > threshold ? Math.sign(axis) : 0)
    const vertical = down(12) ? -1 : down(13) ? 1 : direction(pad.axes[1] ?? 0)
    const horizontal = down(14) ? -1 : down(15) ? 1 : direction(pad.axes[0] ?? 0)
    const { confirm } = settings.value
    let active = 0
    for (let i = 0; i < 16; i++) if (down(i)) active |= 1 << i
    const pressed = active & ~held
    const hit = (index: number) => !!(pressed & (1 << index))
    held = active
    if (moving) usingPad.value = true

    // Treat each direction as an edge. Sticks can change direction without
    // passing through a neutral frame. Only navigation may auto-repeat.
    const code = vertical
      ? vertical > 0
        ? 'ArrowDown'
        : 'ArrowUp'
      : horizontal
        ? horizontal > 0
          ? 'ArrowRight'
          : 'ArrowLeft'
        : ''
    const move = !!code && (code !== lastDirection || now >= repeatAt)
    if (move) repeatAt = now + (code === lastDirection ? 115 : 380)
    lastDirection = code
    if (!pressed && !move) return

    const dialog = topDialog()
    const playing =
      !dialog && document.querySelector('.session[data-stage="playing"][data-paused="false"]')
    if (playing) {
      // Face buttons belong to gameplay here, including the menu Back key.
      // Do not scroll a newly opened menu with a held movement stick.
      repeatAt = Infinity
      const extra = [8, 11, 12, 13, 14, 15].find(hit)
      if (hit(9)) window.dispatchEvent(new Event('cv-pause'))
      else if (extra !== undefined) {
        window.dispatchEvent(
          new CustomEvent('cv-pad', {
            detail: String(extra),
            cancelable: true,
          }),
        )
      }
      return
    }
    if (hit(9) || hit(1 - confirm)) {
      const cancel = dialog?.querySelector<HTMLElement>('[data-back], .block-panel header button')
      if (cancel) cancel.click()
      else if (dialog) location.hash = '/'
      else if (document.querySelector('.session:not(.configuring)'))
        window.dispatchEvent(new Event('cv-pause'))
      else document.querySelector<HTMLElement>('[data-back]')?.click()
      return
    }
    const activate = hit(confirm)
    const inventory = dialog
      ? dialog.querySelector<HTMLElement>('.block-panel.inventory')
      : document.querySelector<HTMLElement>('.session .inventory')
    if (inventory) {
      const shoulder = [4, 5, 6, 7].find(hit)
      if (shoulder !== undefined && inventory.matches('.creative-browser')) {
        inventory.dispatchEvent(new CustomEvent('cv-catalog', { detail: shoulder }))
        return
      }
      const focused = inventory.querySelector<HTMLElement>(':focus')
      const item = focused ?? inventory.querySelector<HTMLElement>('[data-slot], [data-choice]')
      if (!item) return
      if (!focused) item.focus()
      if (activate) item.click()
      else if (hit(3) && item.matches('[data-slot], [data-choice]'))
        item.dispatchEvent(new MouseEvent('click', { shiftKey: true, bubbles: true }))
      else if (hit(2) && item.matches('[data-slot]'))
        item.dispatchEvent(new MouseEvent('contextmenu', { bubbles: true }))
      else if (move && focused)
        item.dispatchEvent(new KeyboardEvent('keydown', { code, bubbles: true, cancelable: true }))
      return
    }
    if (move || activate) navigate(vertical || horizontal, !vertical && !!horizontal, activate)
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
