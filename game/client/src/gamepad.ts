import { onMounted, onBeforeUnmount, ref, type Ref } from 'vue'
import type { Settings } from './settings'

function navigate(step: number, horizontal: boolean, activate: boolean) {
  const root = document.querySelector('dialog[open]') ?? document.querySelector('.session,main')
  if (!root) return
  const widgets = Array.from(
    root.querySelectorAll<HTMLElement>('button:enabled,a[href],select:enabled,input:enabled'),
  ).filter((el) => el.getClientRects().length)
  const current = document.activeElement as HTMLElement
  const index = widgets.indexOf(current)
  if (index < 0) {
    const first =
      widgets.find((el) => el.matches('.shelf button:not(.quiet),.session button')) ?? widgets[0]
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
  let held = false
  let index: number | undefined
  function reset() {
    usingPad.value = false
    held = true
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
    const active = !!(vertical || horizontal || down(0) || down(1) || down(9))
    if (!active) {
      held = false
      return
    }
    if (held) return
    held = true
    usingPad.value = true
    if (down(9) || down(1 - confirm)) {
      if (document.querySelector('dialog[open]')) location.hash = '/'
      else if (document.querySelector('.session')) window.dispatchEvent(new Event('cv-pause'))
      else document.querySelector<HTMLElement>('[data-back]')?.click()
    } else if (!document.querySelector('.session[data-stage="playing"][data-paused="false"]')) {
      navigate(vertical || horizontal, !!horizontal, !!down(confirm))
    }
  }
  onMounted(() => {
    const options = { signal: life.signal }
    const desktop = () => {
      usingPad.value = false
    }
    window.addEventListener('keydown', desktop, options)
    window.addEventListener('pointerdown', desktop, options)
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
