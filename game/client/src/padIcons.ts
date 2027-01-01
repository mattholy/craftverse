import { computed, inject, shallowRef, type InjectionKey, type ShallowRef } from 'vue'
import { physicalButton, type PadAction, type PadFamily, type Settings } from './settings'

// Gamepad.id is browser-specific. Keep the identifier in memory only and
// prefer an explicit vendor over ambiguous names like "Wireless Controller".
export function detectPad(id = ''): PadFamily | undefined {
  const vendor = /(?:\bvendor(?: id)?[:= ]+|\bvid[_:-]?|^)(?:0x)?([0-9a-f]{4})(?=\b|_)/i
    .exec(id.trim())?.[1]
    ?.toLowerCase()
  if (vendor === '054c') return 'playstation'
  if (vendor === '057e') return 'switch'
  if (vendor === '045e') return 'xbox'
  if (/dualsense|dual\s?shock|playstation|\bps[345]\b|\bsony\b/i.test(id)) return 'playstation'
  if (/nintendo|switch\s+pro|joy[- ]?con/i.test(id)) return 'switch'
  if (/xbox|xinput/i.test(id)) return 'xbox'
}

// W3C standard layout, in physical order (south, east, west, north).
const common = ['L3', 'R3', '↑', '↓', '←', '→']
export const layouts = {
  xbox: ['A', 'B', 'X', 'Y', 'LB', 'RB', 'LT', 'RT', 'View', '☰', ...common],
  playstation: ['×', '○', '□', '△', 'L1', 'R1', 'L2', 'R2', 'Share', 'Options', ...common],
  switch: ['B', 'A', 'Y', 'X', 'L', 'R', 'ZL', 'ZR', '−', '+', ...common],
}
export const controllerKey: InjectionKey<ShallowRef<Gamepad | undefined>> = Symbol('controller')

export function usePadIcons(settings: () => Settings) {
  const controller = inject(controllerKey, shallowRef<Gamepad>())
  const id = computed(() => controller.value?.id)
  const detected = computed(() => detectPad(id.value))
  const family = computed(() => {
    const style = settings().padStyle
    return style === 'auto' ? (detected.value ?? 'xbox') : style
  })
  const padNames = computed(() => layouts[family.value])
  const padName = (action: PadAction) => {
    const s = settings()
    return padNames.value[physicalButton(s, s.padBindings[action])]!
  }
  return { controller, detected, family, padNames, padName }
}
