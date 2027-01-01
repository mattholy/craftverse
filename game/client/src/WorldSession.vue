<script setup lang="ts">
import KeyGuide from './KeyGuide.vue'
import { installAvatar } from './avatar'
import GameDialog from './GameDialog.vue'
import ChatPanel from './multiplayer/ChatPanel.vue'
import { Chat } from './multiplayer/chat'
import { sharing } from './multiplayer/room'
import { localClient } from './multiplayer/transport'
import { Soundscape, sounds } from './sound'
import { applyDefaultTiles } from './defaultTiles'
import { worldBloom } from './worldBloom'
import { openPlay, presentation } from './games'

import { computed, nextTick, watch, onMounted, onBeforeUnmount, ref, shallowRef } from 'vue'
import { usePadIcons } from './padIcons'
import { Controls, bindControls } from './controls'
import { canTransfer } from './tableInput'
import SettingsPanel, { horizonLabel, horizonStatus } from './SettingsPanel.vue'
import StatusStrip from './StatusStrip.vue'
import type { PackAction } from './packActions'
import { FrameStats } from './frameStats'
import {
  controls as controlKeys,
  activeVideo,
  renderSize,
  shortcuts,
  valid,
  type Settings,
} from './settings'
import { failure, msg, t, keyName, type Message } from './i18n'
import WorldContent from './WorldContent.vue'
import { library, activeContent, type Entry } from './ui/packs'
import { selectedTheme } from './ui/theme'
import UiPanel from './ui/UiPanel.vue'
import { createUi, type Recipe, type View } from './ui/host'
import Inventory from './Inventory.vue'
import BlockPanel, { type BlockPanelView, type TableOperation } from './BlockPanel.vue'
import { type PersonalItems, restore } from './checkpoint'
import { digest } from './storage'
import { persist } from './quota'
import { Saves } from './saves'
import { rememberVisit, type Character } from './identity/visits'
import { loadIdentities } from './identity/vault'
import { assertLocation, occupy, readWorld, type World } from './worlds'
import type { Scene, Play } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'

const props = defineProps<{
  world: World
  character: Character
  settings: Settings
  usingPad: boolean
}>()
const emit = defineEmits<{ leave: []; inspect: [event: MouseEvent]; settings: [value: Settings] }>()
let theme = selectedTheme(props.settings.theme)
let ui: ReturnType<typeof createUi>
let hud: ReturnType<typeof ui.registry.list> = []
const stage = ref<'resources' | 'world' | 'spawn' | 'playing'>('resources')
const error = shallowRef<Message>()
const canvas = ref<HTMLCanvasElement>()
// Keep the back action available after renderer failure until the screen closes.
const screen = new AbortController()
const life = new AbortController()
const { signal } = life
let sound: Soundscape | undefined
let scene: Scene | undefined
const effect = worldBloom(() => {
  if (paused.value) draw()
})
const bloomProblem = effect.problem
let saves: Saves | undefined
const saveStatus = computed(() => (stage.value === 'playing' ? saves?.status.value : undefined))
const protectedStorage = ref(true)
const rescueFailed = ref(false)
async function rescue() {
  rescueFailed.value = false
  try {
    await saves?.rescue()
  } catch {
    rescueFailed.value = true
  }
}
const exiting = ref(false)
let autosave = 0
let timer = 0
const locked = ref(false)
const flying = ref(false)
const lockError = ref(false)
let yaw = 0
let pitch = -0.48
let previous = 0
let host: Play | undefined
let memory: WebAssembly.Memory | undefined
let remainder = 0
let flight = false
let edits = 0
let items: string[] = []
const icons = shallowRef<Record<string, string>>({})
const colors = ref<string[]>([])
const slots = ref([0, 1, 2, 3, 4, 5, 6, 7, 8])
const selected = ref(0)
const inventory = ref(false)
const blockPanel = shallowRef<BlockPanelView>()
const inventoryMode = ref<'personal' | 'craft' | 'default'>('default')
const perspective = ref(0)
const quickPanel = ref<'emote' | 'chat'>()
const emotes = ['wave', 'nod', 'cheer', 'shake'] as const
const gestures = ['👋', '👍', '🙌', '🙅']
const gesture = ref<number>()
let hideGesture = 0
const localChat = new Chat()
localChat.send = (text) => localChat.receive({ name: props.character.name, id: '0', text })
const chat = computed(() => shared.value?.chat ?? localChat)
function showQuick(kind: 'emote' | 'chat') {
  pause()
  quickPanel.value = kind
  nextTick(() =>
    document
      .querySelector<HTMLElement>(kind === 'chat' ? 'dialog .chat input' : 'dialog .emotes button')
      ?.focus(),
  )
}
function performEmote(index: number) {
  scene?.emote(index)
  chat.value.send?.(gestures[index]!)
  gesture.value = index
  hideGesture = performance.now() + 2200
  resume()
}
function dropOne() {
  if (!host || mode.value === 'spectator') return
  if (creative) {
    if (slots.value[selected.value] !== -1) choose(-1)
    return
  }
  if (!held.value) return
  const ok =
    host.command(
      host.epoch(),
      JSON.stringify({ throw: { from: ['backpack', selected.value], one: true } }),
    ) === 'ok'
  if (ok) {
    saves?.mark()
    refresh()
  } else {
    notice.value = msg('survival.rejected')
    until = performance.now() + 1200
  }
}
const hidden = ref(false)
const horizon = shallowRef({
  requested: 0,
  actual: 0,
  budget: 0,
  state: msg('settings.horizonOff'),
})
const frames = new FrameStats()
const metrics = shallowRef<{
  width: string
  height: string
  render: number
  display: number
  a: string
  b: string
  draws: number
  upload: number
  buffer: number
}>()
const showStats = ref(props.settings.fps)
const progress = ref(0)
type Policy = 'base' | 'adventure' | 'spectator' | 'hardcore'
const mode = ref<Policy>('base')
const modes = ref<Policy[]>([])
const legacyNight = ref(false)
const hasFauna = ref(false)
const confirmHardcore = ref(false)
function changeMode(event: Event) {
  const el = event.currentTarget as HTMLSelectElement
  const name = el.value as Policy
  if (name === 'hardcore') confirmHardcore.value = true
  else applyMode(name)
  el.value = mode.value
}
function applyMode(name: Policy) {
  confirmHardcore.value = false
  if (host && paused.value && host.command(host.epoch(), JSON.stringify({ mode: name })) === 'ok') {
    mode.value = name
    saves?.mark()
  }
}
const creative = props.world.mode === 'creative'
const survival = shallowRef<View>()
const dead = computed(() => survival.value?.vitals?.health?.[0] === 0)
const lifeState = computed(() => survival.value?.items.workshop.life)
const unsafe = ref(false)
function revive() {
  if (!host || exiting.value) return
  unsafe.value = host.command(host.epoch(), '"respawn"') !== 'ok'
  if (unsafe.value) return
  controls.crawling = false
  saves?.mark()
  refresh()
  resume()
}
const hands = computed(() => survival.value?.items.backpack.slice(0, 9) ?? [])
const held = computed(() => hands.value[selected.value])
const notice = ref<Message>()
let released = true
let until = 0
let observed = 0
function refresh() {
  if (!host || (creative && !hud.length)) return
  const view: View = JSON.parse(host.inventory_view())
  if (!creative) survival.value = view
  if (hud.length) ui.updateCapacity(view.items.backpack)
}
function readPanel(): BlockPanelView | null {
  if (!host) return null
  const data = host.command(host.epoch(), '"block_panel"')
  if (!data.startsWith('{')) return null
  const view: BlockPanelView = JSON.parse(data)
  // Creative selection belongs to the local palette, separate from survival stacks.
  if (creative) {
    delete view.revision
    view.backpack.fill(null)
    for (const [i, index] of slots.value.entries()) {
      const item = items[index]
      view.backpack[i] = item ? { item, count: 1 } : null
    }
  }
  return view
}

// Keep only the selection and failure feedback in the client. The live
// backpack, cursor and workspace slots all come from the same snapshot.
const panelActions = shallowRef<{
  recipes?: Recipe[]
  chosen?: Recipe
  rejected?: boolean
}>()

function chooseRecipe(chosen: Recipe) {
  if (!panelActions.value?.recipes) return
  if (chosen.available) operatePanel({ recipe: chosen.id })
  else panelActions.value = { recipes: panelActions.value.recipes, chosen }
}

function displayPanel(view: BlockPanelView) {
  const previous = blockPanel.value
  blockPanel.value = view
  if (previous?.kind === view.kind && previous.revision === view.revision) return
  panelActions.value = undefined
  if (!host || typeof view.revision !== 'number') return
  if (canTransfer(view)) panelActions.value = {}
  else if (view.kind === 'crafting') {
    const data = host.command(host.epoch(), '"table_book"')
    if (data.startsWith('[')) panelActions.value = { recipes: JSON.parse(data) }
  }
}

function operatePanel(action: TableOperation | { recipe: string }) {
  const revision = blockPanel.value?.revision
  if (!host || !panelActions.value || typeof revision !== 'number') return
  const result = host.command(host.epoch(), JSON.stringify({ table: { revision, action } }))
  if (result === 'ok') saves?.mark()
  const view = readPanel()
  if (!view) {
    resume()
    return
  }
  displayPanel(view)
  if (result !== 'ok' && panelActions.value)
    panelActions.value = { recipes: panelActions.value.recipes, rejected: true }
}

function useTarget() {
  if (!host) return 'rejected'
  const result = host.command(
    host.epoch(),
    JSON.stringify({
      verb: 'use',
      yaw,
      pitch,
      slot: selected.value,
      held: creative ? items[slots.value[selected.value]!] : undefined,
    }),
  )
  if (result === 'ok') {
    const view = readPanel()
    if (view) {
      displayPanel(view)
      paused.value = true
      stop()
      previous = performance.now()
      remainder = 0
      frame = requestAnimationFrame(panelTick)
    } else {
      saves?.mark()
      refresh()
    }
  } else if (result !== 'pass') {
    notice.value = { key: 'survival.rejected' }
    until = performance.now() + 1200
  }
  return result
}

// The panel captures controls. The host keeps ticking without movement input.
function panelTick(now: number) {
  if (!host || !blockPanel.value || signal.aborted) return
  remainder += Math.max(0, Math.min(0.08, (now - previous) / 1000)) * 60
  previous = now
  while (remainder >= 1) {
    if (host.step_input(yaw, 0, 0, 0)) saves?.mark()
    remainder--
  }
  if (now - observed >= 100) {
    observed = now
    const view = readPanel()
    if (!view) {
      resume()
      return
    }
    displayPanel(view)
    draw()
  }
  if (blockPanel.value) frame = requestAnimationFrame(panelTick)
}
function closePanel() {
  if (!blockPanel.value) return
  cancelAnimationFrame(frame)
  host?.command(host.epoch(), '"cancel"')
  if (panelActions.value) saves?.mark()
  blockPanel.value = undefined
  panelActions.value = undefined
}

function interact(place: boolean) {
  if (!host || paused.value) return
  if (place && useTarget() !== 'pass') return
  if (place && creative && slots.value[selected.value] === -1) return
  const item = creative ? (items[slots.value[selected.value]!] ?? '') : String(selected.value)
  const hit = place ? host.target(yaw, pitch) : undefined
  const event = host.request_edit(yaw, pitch, place, item)
  const result = event ? host.commit_edit(event) : 'rejected'
  if (result === 'ok') {
    saves?.mark()
    if (hit) sound?.place(hit, host.eye(), yaw)
    edits++
    notice.value = undefined
  }
  if (creative) return
  refresh()
  if (result === 'working') {
    notice.value = { key: 'survival.mining', params: { percent: survival.value!.mining } }
  } else {
    released = false
    if (result === 'denied' || result === 'full' || result === 'rejected')
      notice.value = { key: `survival.${result}` }
  }
  until = performance.now() + 1200
}
const label = (id: number) => (id < 0 ? t('bag.empty') : ui.name(items[id]!))
function cycle(delta: number) {
  saves?.mark()
  const count = creative ? 9 : hands.value.length
  selected.value = (selected.value + count + (delta % count)) % count
}
function openInventory(mode: 'personal' | 'craft' | 'default' = 'default') {
  if (paused.value) return
  inventoryMode.value = mode
  pause()
  refresh()
  if (!dead.value) inventory.value = true
}
function select(slot: number) {
  saves?.mark()
  selected.value = slot
}
function choose(id: number, slot = selected.value) {
  select(slot)
  slots.value[selected.value] = id
  if (inventory.value && !ui.tabs.length) resume()
}
const configuring = ref(false)
let extra: PackAction[] = []
let pack: ReturnType<typeof presentation>
const caption = ref<'wind' | 'place' | 'step'>()
let hideCaption = 0
// A running session keeps its own selection, even if another tab edits the library.
const content = { world: props.world.id, entries: undefined as Entry[] | undefined }
function configureUi(settings: Settings) {
  const { mods, themes, bloom } = activeContent(content.world, content.entries ?? [])
  theme = selectedTheme(settings.theme, pack.theme, themes)
  if (theme.rejected.length) throw new Error('cv:uiInvalid')
  const next = createUi(mods, pack, host?.portable_storage())
  ui?.registry.clear()
  ui = next
  hud = ui.registry.list('hud')
  if (effect.configure(bloom) && stage.value === 'playing' && paused.value) draw()
  if (stage.value === 'playing') refresh()
}

function configure(settings: Settings) {
  const video = activeVideo(settings)
  host?.set_distance(video.distance)
  host?.set_budget(video.budget)
  configureUi(settings)
  sound?.stop()
  caption.value = undefined
  sound = new Soundscape(sounds(pack.audio), settings.volume, (cue) => {
    if (!settings.cues) return
    caption.value = cue
    hideCaption = performance.now() + 950
  })
  extra = pack.actions
}
function applySettings(value: Settings) {
  controls.settings = value
  const previous = props.settings
  const before = activeVideo(previous)
  const after = activeVideo(value)
  if (previous.fps !== value.fps) showStats.value = value.fps
  if (
    previous.theme !== value.theme ||
    previous.cues !== value.cues ||
    previous.volume !== value.volume
  )
    configure(value)
  else {
    if (before.distance !== after.distance) host?.set_distance(after.distance)
    if (before.budget !== after.budget) host?.set_budget(after.budget)
  }
  const redraw =
    before.height !== after.height ||
    before.distance !== after.distance ||
    before.budget !== after.budget
  emit('settings', value)
  if (redraw) void nextTick(draw)
}
function bound(code: string, pad = false) {
  if (paused.value || stage.value !== 'playing' || error.value || !extra.length) return false
  const bindings = props.settings.bindings
  if (
    !valid(
      props.settings,
      extra.map((a) => a.id),
    )
  )
    return false
  const found = extra.find((a) => bindings[a.id]?.[pad ? 'pad' : 'key'] === code)
  if (!found) return false
  if (found.intent === 'inventory') openInventory()
  else hidden.value = !hidden.value
  return true
}
function shortcut(e: KeyboardEvent) {
  if (e.defaultPrevented || e.repeat || stage.value !== 'playing' || error.value) return
  if (inventory.value || blockPanel.value) {
    if (
      e.code === 'Escape' ||
      (e.code === props.settings.inventory && !(e.target instanceof HTMLInputElement))
    ) {
      e.preventDefault()
      resume()
    }
    return
  }
  if (paused.value) return
  if (bound(e.code)) {
    e.preventDefault()
    return
  }
  if (
    host &&
    !creative &&
    lifeState.value &&
    e.code === 'KeyF' &&
    !controlKeys.some((key) => props.settings[key] === e.code)
  ) {
    e.preventDefault()
    if (
      host.command(host.epoch(), JSON.stringify({ offhand: ['backpack', selected.value] })) === 'ok'
    ) {
      saves?.mark()
      refresh()
    }
    return
  }
  const verb = shortcuts[e.code]
  if (host && verb) {
    e.preventDefault()
    if (verb === 'use') {
      usePending = true
      return
    }
    const ok =
      host.command(host.epoch(), JSON.stringify({ verb, yaw, pitch, slot: selected.value })) ===
      'ok'
    if (ok) saves?.mark()
    refresh()
    notice.value = { key: ok ? 'fieldMap.used' : 'survival.rejected' }
    until = performance.now() + 1200
    return
  }
  if (e.code === 'KeyQ' && !controlKeys.some((k) => props.settings[k] === e.code)) {
    e.preventDefault()
    dropOne()
  }
  if (e.code === 'F3') {
    e.preventDefault()
    showStats.value = !showStats.value
  }
  if (e.code === 'F1') {
    e.preventDefault()
    hidden.value = !hidden.value
  }
  if (e.code === props.settings.inventory) {
    e.preventDefault()
    openInventory()
  } else if (
    /^Digit[1-9]$/.test(e.code) &&
    (creative || Number(e.code.at(-1)) <= hands.value.length)
  ) {
    saves?.mark()
    selected.value = Number(e.code.at(-1)) - 1
  }
}
function ownsMouse() {
  return document.pointerLockElement === canvas.value
}
async function capture() {
  if (
    configuring.value ||
    dead.value ||
    exiting.value ||
    error.value ||
    inventory.value ||
    blockPanel.value ||
    stage.value !== 'playing' ||
    signal.aborted ||
    ownsMouse()
  )
    return
  if (paused.value) resume()
  lockError.value = false
  try {
    await canvas.value!.requestPointerLock()
    if (signal.aborted && document.pointerLockElement) document.exitPointerLock()
  } catch {
    lockFailed()
  }
}
function lockChanged() {
  const wasLocked = locked.value
  locked.value = ownsMouse()
  if (locked.value) {
    controls.suspend()
    if (paused.value) document.exitPointerLock()
  } else if (wasLocked && !blockPanel.value) pause()
}
const paused = ref(false)
const panel = ref<'world' | 'multiplayer'>()
function loseFocus() {
  if (inventory.value && bag.value?.settle()) inventory.value = false
  pause()
}
function lockFailed() {
  lockError.value = true
  pause()
}
const { controller, padName, padNames } = usePadIcons(() => props.settings)
const controls = new Controls(props.settings)
let dispose: (() => void) | undefined
let frame = 0
let usePending = false
function stop() {
  usePending = false
  sound?.stop()
  if (ownsMouse()) {
    locked.value = false
    document.exitPointerLock()
  }
  cancelAnimationFrame(frame)
  dispose?.()
  dispose = undefined
  controls.suspend()
}
function tick(now: number) {
  if (signal.aborted || paused.value) return
  frames.display()
  const dt = Math.min(0.08, Math.max(0, (now - previous) / 1000))
  previous = now
  const { look, movement, dig } = controls.sample(controller.value, flying.value, now)
  if (controls.inventory || controls.crafting) {
    openInventory(controls.inventory ? 'personal' : 'craft')
    return
  }
  switch (controls.shortcut) {
    case 'emote':
    case 'chat':
      showQuick(controls.shortcut)
      return
    case 'drop':
      dropOne()
      break
    case 'perspective':
      perspective.value = (perspective.value + 1) % 3
      break
  }
  if (now > hideGesture) gesture.value = undefined
  if (controls.cycle) {
    cycle(controls.cycle)
    controls.cycle = 0
  }
  const factor = controls.source === 'gamepad' ? dt * 0.028 : 0.0025
  if (look[0] || look[1]) {
    saves?.mark()
    yaw = (yaw + look[0] * factor) % (2 * Math.PI)
    pitch = Math.max(-1.56, Math.min(1.56, pitch - look[1] * factor))
  }
  if (now > hideCaption) caption.value = undefined
  if (now > until) notice.value = undefined
  // Resolve use and placement only after the host has sampled this step's crouch input.
  remainder += dt * 60
  const stepping = remainder >= 1
  const presses = stepping ? controls.takeEdits() : []
  if (!creative && (!dig || presses.includes(false))) {
    released = true
    if (notice.value?.key === 'survival.mining') {
      host?.command(host.epoch(), '"cancel"')
      notice.value = undefined
    }
  }
  if (controls.takeFlight() && creative) flight = true
  while (host && remainder >= 1) {
    if (host.step_input(yaw, movement[0], movement[1], controls.buttons(flight))) saves?.mark()
    if (!creative && dig && released) interact(false)
    flight = false
    remainder--
  }
  if (!creative && now - observed >= 100) {
    refresh()
    observed = now
  }
  if (dead.value) {
    pause()
    draw()
    return
  }
  progress.value = ui.portable ? (host?.kiln_progress() ?? 0) : 0
  if (host) sound?.move(host.eye(), yaw, host.walking_surface())
  host?.stream()
  if (stepping && usePending) {
    usePending = false
    useTarget()
  }
  for (const place of presses) {
    if (creative || place) interact(place)
  }
  if (paused.value) return
  draw()
  if (!signal.aborted) frame = requestAnimationFrame(tick)
}
function pause() {
  closePanel()
  if (stage.value !== 'playing' || signal.aborted || paused.value) return
  host?.command(host.epoch(), '"cancel"')
  notice.value = undefined
  paused.value = true
  stop()
}
const bag = ref<InstanceType<typeof Inventory>>()
function resume() {
  if (signal.aborted || error.value || exiting.value) return
  if (inventory.value && bag.value && !bag.value.settle()) return
  closePanel()
  refresh()
  if (dead.value) {
    paused.value = true
    return
  }
  quickPanel.value = undefined
  inventory.value = false
  paused.value = false
  sound?.start()
  controls.suspend()
  flight = false
  remainder = 0
  previous = performance.now()
  frames.reset(previous)
  metrics.value = undefined
  dispose = bindControls(window, controls, ownsMouse)
  frame = requestAnimationFrame(tick)
}
function toggle() {
  if (configuring.value) {
    configuring.value = false
    return
  }
  if (stage.value !== 'playing' || error.value) leave()
  else if (dead.value) return
  else if (paused.value) resume()
  else pause()
}
function release() {
  closePanel()
  stop()
  ui?.registry.clear()
  life.abort()
  clearInterval(autosave)
  clearTimeout(timer)
  if (host)
    window.dispatchEvent(new CustomEvent('cv-release', { detail: Array.from(host.close()) }))
  host?.free()
  host = undefined
  effect.configure(0)
  scene?.free()
  scene = undefined
}
function fail(e: unknown) {
  quickPanel.value = undefined
  panel.value = undefined
  confirmHardcore.value = false
  stopSharing()
  if (signal.aborted) return
  if (stage.value === 'playing') {
    // A lost device must not take the unsaved CPU journal with it.
    configuring.value = false
    inventory.value = false
    pause()
    effect.configure(0)
    scene?.free()
    scene = undefined
  } else release()
  error.value = failure(e)
}
function draw() {
  const el = canvas.value
  if (!scene || !el || !host) return
  const [w, h] = renderSize(
    activeVideo(props.settings).height,
    el.clientWidth,
    el.clientHeight,
    devicePixelRatio,
  )
  if (!w || !h) return
  if (el.width !== w) el.width = w
  if (el.height !== h) el.height = h
  try {
    const eye = host.eye()
    el.dataset.stream = host.pressure().join(',')
    el.dataset.eye = eye.join(',')
    flying.value = host.flying()
    el.dataset.flying = String(flying.value)
    const target = host.target(yaw, pitch)
    el.dataset.target = target.join(',')
    el.dataset.edits = String(edits)
    scene.perspective(perspective.value)
    el.dataset.perspective = String(perspective.value)
    const result = scene.first_person(w, h, host, target, yaw, pitch)
    effect.afterDraw(scene, el)
    const range = host.distance_stats()
    el.dataset.horizon = range.join(',')
    const state = horizonStatus(range)
    if (
      horizon.value.actual !== range[1] ||
      horizon.value.requested !== range[0] ||
      horizon.value.budget !== range[2]! / 1024 ||
      horizon.value.state.key !== state
    )
      horizon.value = {
        requested: range[0]!,
        actual: range[1]!,
        budget: range[2]! / 1024,
        state: msg(state),
      }
    el.dataset.render = result.subarray(0, 7).join(',')
    el.dataset.dynamicBytes = String(result[7])
    if (!paused.value) {
      const stats = frames.submit(performance.now())
      if (stats)
        metrics.value = {
          width: String(w),
          height: String(h),
          render: stats.render,
          display: stats.display,
          a: stats.p95?.toFixed(2) ?? '–',
          b: stats.p99?.toFixed(2) ?? '–',
          draws: result[0]!,
          upload: Math.ceil(result[1]! / 1024),
          buffer: Math.ceil(result[3]! / 1024),
        }
    }
    el.dataset.wasm = String(memory?.buffer.byteLength)
    el.dataset.view = [yaw, pitch].join(',')
  } catch (e) {
    fail(e)
  }
}
watch(saveStatus, (status) => {
  if (status === 'failed') {
    quickPanel.value = undefined
    panel.value = undefined
    confirmHardcore.value = false
    configuring.value = false
    inventory.value = false
    pause()
  }
})
const {
  code,
  applicants,
  members,
  active: shared,
  problem: roomError,
  open,
  stop: stopSharing,
} = sharing(signal, () => save(false))
function endRoom() {
  stopSharing()
  void save(false)
}
function share() {
  if (host)
    void open({
      chat: new Chat(),
      play: host,
      character: props.character,
      world: props.world.id,
      view: () => ({
        yaw,
        paused: (paused.value && !blockPanel.value) || mode.value === 'spectator',
      }),
      guest: (key) => saves!.guest(key),
      dirty: () => saves?.mark(),
    })
}
async function save(exit: boolean) {
  if (exit) stopSharing()
  if (exiting.value) return false
  configuring.value = false
  if (host && saves && stage.value === 'playing') {
    inventory.value = false
    pause()
    exiting.value = true
    try {
      // Finish an in-flight autosave, then flush any input it did not include.
      do {
        if (!(await saves.save())) return false
      } while (saves.status.value === 'dirty' && !signal.aborted && !shared.value)
    } finally {
      exiting.value = false
    }
  }
  if (exit) emit('leave')
  return true
}
const leave = () => save(true)
defineExpose({ leave, configuring })
async function load() {
  timer = window.setTimeout(() => fail('cv:timeout'), 20000)
  try {
    const [gpu, response] = await Promise.all([
      import('./generated/gpu.js'),
      fetch(url, { signal }),
    ])
    if (!response.ok) throw new Error('cv:resource')
    const bytes = await response.arrayBuffer()
    signal.throwIfAborted()
    const runtime = await gpu.default({ module_or_path: bytes })
    memory = runtime.memory
    signal.throwIfAborted()
    stage.value = 'world'
    void persist().then((ok) => (protectedStorage.value = ok))
    await occupy(props.world, signal)
    try {
      content.entries = library()
    } catch {
      // An unavailable library must not prevent the world from opening.
      content.entries = undefined
    }
    await assertLocation(props.world)
    const storage = await readWorld(props.world)
    const active = await loadIdentities().then(
      ({ active }) => active,
      () => undefined,
    )
    if (!active || active.publicKey !== props.character.publicKey)
      throw new Error('cv:characterRequired')
    const player = 'player/' + active.publicKey
    signal.throwIfAborted()
    stage.value = 'spawn'
    const next = await gpu.open_play(canvas.value!)
    if (signal.aborted) return next.free()
    scene = next
    installAvatar(scene, active.profile)
    if (__RENDER_PROBE__) {
      const probe = sessionStorage.getItem('drawProbe') ?? '0'
      scene.probe(Number(probe))
      canvas.value!.dataset.probe = probe
    }
    scene.on_lost((detail) => fail('cv:lost:' + detail))
    host = await openPlay(gpu, props.world, storage.save)
    if (signal.aborted) {
      host.free()
      host = undefined
      return
    }
    const tiles = await applyDefaultTiles(scene, host, signal)
    signal.throwIfAborted()
    icons.value = tiles.icons
    canvas.value!.dataset.tiles = String(tiles.count)
    pack = presentation(host)
    configure(props.settings)
    items = JSON.parse(host.directory())
    slots.value = Array.from({ length: 9 }, (_, i) => i % items.length)
    const { state: saved, migration } = await restore(
      host,
      props.world,
      player,
      storage.dir,
      storage.save,
      signal,
    )
    signal.throwIfAborted()
    if (props.world.night) {
      legacyNight.value = host.command(host.epoch(), '"climate"') === 'null'
      if (!legacyNight.value && !storage.save.revision && !host.start_night())
        throw new Error('cv:worldRead')
    }
    const participant = 'player/' + (await digest(props.world.id + '/' + player))
    signal.throwIfAborted()
    if (
      !host.bind_actor(participant) ||
      !host.bind_world('local:save:w' + props.world.id.replaceAll('-', ''))
    )
      throw new Error('cv:worldRead')
    if (saved) {
      controls.crawling = JSON.parse(host.player()).crawling === true
      yaw = saved.yaw
      pitch = saved.pitch
      slots.value = saved.slots
      selected.value = saved.selected
    }
    refresh()
    const policy = JSON.parse(host.command(host.epoch(), '"policies"'))
    modes.value = policy.options
    mode.value = policy.active
    hasFauna.value = host.command(host.epoch(), '"fauna"') === 'yes'
    colors.value = Array.from(host.colors(), (rgb) => '#' + rgb.toString(16).padStart(6, '0'))
    clearTimeout(timer)
    saves = new Saves(
      host,
      player,
      () => ({
        yaw,
        pitch,
        ...(JSON.parse(host!.items()) as PersonalItems),
        slots: slots.value,
        selected: selected.value,
      }),
      {
        dir: storage.dir,
        world: props.world,
        base: storage.save,
        recipe: host.recipe(),
        lock: host.package_lock(),
        migration,
      },
    )
    autosave = window.setInterval(() => {
      if (saves?.status.value === 'dirty' && !exiting.value) void saves.save()
    }, 5000)
    stage.value = 'playing'
    if (document.hidden || !document.hasFocus()) pause()
    else resume()
    window.addEventListener('resize', draw, { signal })
    draw()
    if (!error.value) rememberVisit({ world: props.world.id }, props.character)
  } catch (e) {
    fail(e)
  }
}
onMounted(() => {
  const { signal } = screen
  document.addEventListener('pointerlockchange', lockChanged, { signal })
  document.addEventListener('pointerlockerror', lockFailed, { signal })
  window.addEventListener(
    'beforeunload',
    (e) => {
      if (saveStatus.value && saveStatus.value !== 'saved') {
        e.preventDefault()
        e.returnValue = true
      }
    },
    { signal },
  )
  window.addEventListener('pointerdown', () => sound?.unlock(), { signal })
  window.addEventListener('keydown', () => sound?.unlock(), { signal })
  window.addEventListener('pagehide', leave, { signal })
  window.addEventListener(
    'cv-pad',
    (e) => {
      if (bound((e as CustomEvent).detail, true)) e.preventDefault()
    },
    { signal },
  )
  window.addEventListener(
    'mousedown',
    (e) => {
      if (ownsMouse() && e.button === 1 && bound('Mouse1')) e.preventDefault()
    },
    { signal },
  )
  window.addEventListener('cv-pause', toggle, { signal })
  window.addEventListener('blur', loseFocus, { signal })
  window.addEventListener('gamepaddisconnected', pause, { signal })
  document.addEventListener(
    'visibilitychange',
    () => {
      if (document.hidden) {
        loseFocus()
        if (saveStatus.value === 'dirty') void saves?.save()
      }
    },
    { signal },
  )
  window.addEventListener(
    'wheel',
    (e) => {
      if (!host || paused.value || !e.deltaY) return
      e.preventDefault()
      cycle(Math.sign(e.deltaY))
    },
    { signal, passive: false },
  )
  window.addEventListener(
    'keydown',
    (e) => {
      // A modal may lose its focused control after a world action. Let native Escape close it.
      if (document.querySelector('dialog[open]')) return
      shortcut(e)
      if (!e.defaultPrevented && e.code === 'Escape' && !e.repeat) {
        if (ownsMouse()) document.exitPointerLock()
        else toggle()
      }
    },
    { signal },
  )
  void load()
})
onBeforeUnmount(() => {
  screen.abort()
  release()
})
</script>
<template>
  <canvas
    ref="canvas"
    @click="capture"
    @contextmenu.prevent
    :class="{ night: legacyNight }"
    :aria-label="world.name"
  ></canvas>
  <KeyGuide
    v-if="settings.guide && !hidden && !paused && !error && stage === 'playing'"
    :settings="settings"
    :pad="usingPad"
    :creative="creative"
    :flying="flying"
    :locked="locked"
  />
  <div
    class="extra-hud"
    :style="theme.style"
    v-if="hud.length && !hidden && !paused && !error && stage === 'playing'"
  >
    <UiPanel v-for="panel in hud" :key="panel.id" :panel="panel" />
  </div>
  <div
    class="firing"
    :style="theme.style"
    v-if="progress && !hidden && !paused && !error && stage === 'playing'"
    :data-progress="progress"
  >
    {{ t('bag.firing', { percent: progress }) }}
  </div>
  <i
    v-if="!hidden && !error && !paused && stage === 'playing'"
    class="reticle"
    aria-hidden="true"
  ></i>
  <div
    v-if="creative && !hidden && (!paused || inventory) && !error && stage === 'playing'"
    class="hotbar"
    :style="theme.style"
    :data-theme="theme.sources.surface"
    role="group"
    :aria-label="t('play.bar')"
  >
    <strong v-if="!inventory && slots[selected] !== -1">{{ label(slots[selected]!) }}</strong>
    <span v-for="(id, i) in slots" :key="i" :aria-current="selected === i" :title="label(id)"
      ><i
        v-if="id >= 0"
        class="cube"
        :style="{ color: colors[id], backgroundImage: icons[items[id]!] }"
      ></i
      ><b class="key-index">{{ i + 1 }}</b></span
    >
  </div>
  <div
    v-if="survival && !hidden && !paused && !error && stage === 'playing'"
    class="hotbar hands"
    :style="theme.style"
    :data-theme="theme.sources.surface"
    role="group"
    :aria-label="t('bag.backpack')"
  >
    <strong>{{ notice ? t(notice) : held ? ui.name(held.item) : t('survival.hand') }}</strong>
    <div
      v-if="lifeState?.offhand"
      class="offhand-hud"
      role="img"
      :aria-label="
        t('bag.slot', { group: t('bag.offhand'), index: 1, item: ui.name(lifeState.offhand.item) })
      "
    >
      <i class="cube" :style="{ backgroundImage: icons[lifeState.offhand.item] }"></i>
      <b v-if="lifeState.offhand.count > 1">{{ lifeState.offhand.count }}</b>
    </div>
    <span v-for="(stack, i) in hands" :key="i" :aria-current="selected === i">
      <template v-if="stack"
        ><i
          class="cube"
          :style="{
            color: colors[items.indexOf(stack.item)] ?? '#8cc9d6',
            backgroundImage: icons[stack.item],
          }"
        ></i
        ><b>{{ stack.durability ?? stack.count }}</b></template
      >
      {{ i + 1 }}
    </span>
  </div>
  <aside class="stats" v-if="showStats && metrics && !hidden && !paused && !error">
    <div>{{ t('settings.resolution', metrics) }}</div>
    <div>{{ t('settings.rates', metrics) }}</div>
    <div>{{ t('settings.intervals', metrics) }}</div>
    <div>{{ t('settings.cost', metrics) }}</div>
    <div>{{ horizonLabel(horizon) }}</div>
  </aside>
  <div class="caption" role="status" v-if="caption && !hidden && !paused && !error">
    {{ t(`settings.${caption}`) }}
  </div>
  <StatusStrip
    :values="survival.vitals"
    v-if="survival?.vitals && !hidden && !paused && !error && stage === 'playing'"
  >
    <small v-if="survival.experienceOnly && lifeState">{{
      t('survival.experience', { xp: lifeState.xp })
    }}</small>
    <small v-else-if="survival.growth && lifeState">{{
      t(lifeState.claimed ? 'survival.claimed' : 'survival.xp', {
        xp: lifeState.xp,
        target: survival.growth,
      })
    }}</small>
  </StatusStrip>
  <div
    v-show="!quickPanel && (paused || error || stage !== 'playing')"
    class="session overlay"
    :class="{ expanded: inventory || !!blockPanel, configuring }"
    :style="inventory || blockPanel ? theme.style : undefined"
    :data-theme="inventory || blockPanel ? theme.sources.surface : undefined"
    :data-stage="error ? 'failed' : stage"
    :data-paused="paused"
  >
    <SettingsPanel
      v-if="configuring"
      :settings="settings"
      :actions="extra"
      :content="content"
      :horizon="horizon"
      @change="applySettings"
      @inspect="emit('inspect', $event)"
      @close="configuring = false"
    >
      <template #help>
        <details class="wide">
          <summary>{{ t('settings.help') }}</summary>
          <p>
            {{
              t(usingPad ? 'settings.padGame' : 'settings.keysGame', {
                menu: padNames[9]!,
                crawl: usingPad
                  ? padName('crawl') || t('settings.unbound')
                  : keyName(settings.crawl),
                jump: usingPad ? padName('jump') : keyName(settings.jump),
                crouch: usingPad ? padName('crouch') : keyName(settings.crouch),
                sprint: usingPad ? padName('sprint') : keyName(settings.sprint),
              })
            }}
          </p>
          <p v-if="!creative">{{ t('survival.guide') }}</p>
          <small v-if="!usingPad">{{
            t('fieldMap.use', {
              button: t(settings.mouse ? 'guide.leftMouse' : 'guide.rightMouse'),
            })
          }}</small>
          <small v-if="!usingPad && hasFauna">{{ t('fieldMap.creatures') }}</small>
          <p v-if="!creative">
            {{
              t(usingPad ? 'bag.openPad' : 'bag.open', {
                inventory: usingPad ? padName('inventory') : keyName(settings.inventory),
              })
            }}
          </p>
          <p v-if="creative">
            {{
              t(usingPad ? 'play.pad' : settings.mouse ? 'play.swapped' : 'play.keys', {
                previous: padName('previous'),
                next: padName('next'),
                dig: padName('dig'),
                place: padName('place'),
                inventory: usingPad ? padName('inventory') : keyName(settings.inventory),
              })
            }}
          </p>
        </details>
      </template>
    </SettingsPanel>
    <BlockPanel
      v-else-if="blockPanel"
      :view="blockPanel"
      :recipes="panelActions?.recipes"
      :chosen="panelActions?.chosen"
      :rejected="panelActions?.rejected"
      @choose="chooseRecipe"
      @operate="operatePanel"
      :ui="ui"
      :icons="icons"
      :palette="items"
      :colors="colors"
      @close="resume"
    />
    <Inventory
      v-else-if="inventory && host"
      ref="bag"
      :start-personal="inventoryMode === 'personal'"
      :start-crafting="inventoryMode === 'craft'"
      :settings="settings"
      :host="host"
      :ui="ui"
      :creative="creative"
      :active="selected"
      :hotbar="slots"
      @select="select"
      :colors="colors"
      :icons="icons"
      :palette="items"
      :using-pad="usingPad"
      @choose="choose"
      @close="resume"
      @change="saves?.mark()"
    />
    <template v-else>
      <strong>{{ paused ? t('settings.pauseTitle') : world.name }}</strong>
      <span v-if="paused">{{ world.name }}</span>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <p v-else-if="stage !== 'playing'" role="status">{{ t(`menu.${stage}`) }}</p>
      <p v-if="saveStatus === 'failed'" role="alert">
        {{ t(saves?.full.value ? 'errors.quota' : 'play.saveFailed') }}
      </p>
      <p v-else-if="saveStatus" class="save-status" aria-live="polite" :data-save="saveStatus">
        {{ t(`play.${saveStatus}`) }}
      </p>
      <button v-if="saveStatus === 'failed'" class="quiet" @click="rescue">
        {{ t('play.rescue') }}
      </button>
      <p v-if="rescueFailed" role="alert">{{ t('menu.writeError') }}</p>
      <template v-if="!error && dead">
        <p>{{ t('survival.death') }}</p>
        <small v-if="mode === 'hardcore'">{{ t('fieldMap.permanent') }}</small>
        <button v-else class="revive" :disabled="exiting" @click="revive">
          {{ t('survival.revive') }}
        </button>
        <p v-if="unsafe" role="alert">{{ t('survival.unsafe') }}</p>
      </template>
      <template v-else-if="!error && stage === 'playing'">
        <p v-if="lockError" role="alert">{{ t('settings.lockError') }}</p>
        <button class="resume" :disabled="exiting" @click="resume">
          {{ t('settings.resume') }}
        </button>
        <button
          v-if="localClient()"
          class="multiplayer-settings"
          :disabled="exiting"
          @click="panel = 'multiplayer'"
        >
          {{ t('settings.multiplayer')
          }}<span v-if="applicants.length">{{ applicants.length }}</span>
        </button>
      </template>
      <button
        v-if="stage === 'playing'"
        class="quiet"
        :disabled="exiting || saveStatus === 'saving'"
        @click="save(false)"
      >
        {{ t(saveStatus === 'failed' ? 'play.retry' : 'play.save') }}
      </button>
      <button
        v-if="paused && !error && !dead"
        class="world-settings"
        :disabled="exiting"
        @click="panel = 'world'"
      >
        {{ t('settings.world') }}
      </button>
      <button
        class="settings"
        v-if="paused && !error && !dead"
        :disabled="exiting"
        @click="configuring = true"
      >
        {{ t('settings.title') }}
      </button>
      <button :disabled="exiting" @click="leave">
        {{ t(stage === 'playing' ? 'play.exit' : error ? 'menu.exit' : 'menu.cancel') }}
      </button>
    </template>
  </div>
  <output v-if="gesture !== undefined && !paused && !hidden" class="gesture"
    >{{ gestures[gesture] }} {{ t(`emotes.${emotes[gesture]!}`) }}</output
  >
  <GameDialog v-if="quickPanel" :title="t(`padActions.${quickPanel}`)" @close="resume">
    <div v-if="quickPanel === 'emote'" class="emotes">
      <button v-for="(action, index) in emotes" :key="action" @click="performEmote(index)">
        {{ gestures[index] }} {{ t(`emotes.${action}`) }}
      </button>
    </div>
    <template v-else>
      <small v-if="!shared">{{ t('online.localChat') }}</small>
      <ChatPanel :chat="chat" />
    </template>
  </GameDialog>
  <GameDialog
    v-if="panel === 'world'"
    class="world-overview"
    :title="t('settings.world')"
    @close="panel = undefined"
  >
    <div class="world-options">
      <label v-if="modes.length > 1">
        <span>{{ t('fieldMap.policy') }}</span>
        <select :value="mode" :disabled="exiting || mode === 'hardcore'" @change="changeMode">
          <option v-for="name in modes" :key="name" :value="name">
            {{ t(`fieldMap.${name}`) }}
          </option>
        </select>
      </label>
      <WorldContent v-bind="content" />
      <small v-if="bloomProblem" role="status">{{ t(bloomProblem) }}</small>
      <small v-if="!protectedStorage">{{ t('play.temporary') }}</small>
    </div>
  </GameDialog>
  <GameDialog
    v-if="panel === 'multiplayer'"
    :title="t('settings.multiplayer')"
    @close="panel = undefined"
  >
    <div class="pause-options">
      <button class="quiet share" :disabled="exiting" @click="shared ? endRoom() : share()">
        {{ t(shared ? 'online.stop' : 'online.open') }}
      </button>
      <small v-if="code"
        >{{ t('online.code') }} <output class="room-code">{{ code }}</output></small
      >
      <ChatPanel v-if="shared && members.length" :chat="shared.chat" />
      <label v-for="member in members" :key="member.id" data-room-member>
        <span>{{ member.name }} · {{ member.fingerprint }}</span>
        <input type="checkbox" :checked="member.build" @change="member.setBuild(!member.build)" />
        {{ t('online.buildAccess') }}
      </label>
      <div v-for="a in applicants" :key="a.fingerprint" class="admit">
        {{ a.name }} · {{ a.fingerprint }}
        <button @click="a.decide(true)">{{ t('online.allow') }}</button>
        <button @click="a.decide(true, true)">{{ t('online.builder') }}</button>
        <button @click="a.decide(false)">{{ t('online.deny') }}</button>
      </div>
      <small v-if="roomError">{{ t(roomError) }}</small>
    </div>
  </GameDialog>
  <GameDialog
    v-if="confirmHardcore"
    :title="t('fieldMap.hardcore')"
    :message="t('fieldMap.confirmHard')"
    negative
    :confirm="t('fieldMap.enableHard')"
    @close="confirmHardcore = false"
    @confirm="applyMode('hardcore')"
  />
</template>
<style scoped>
[data-room-member] {
  display: flex;
  align-items: center;
  gap: 0.5rem;
}
[data-room-member] span {
  flex: 1;
  overflow-wrap: anywhere;
}
.room-code {
  user-select: text;
  color: #fc9;
}
.stats {
  position: fixed;
  top: 82px;
  left: 12px;
  pointer-events: none;
  padding: 6px 10px;
  color: white;
  background: #090911b8;
  font: 14px/1.5 monospace;
}
.caption {
  position: fixed;
  bottom: 22%;
  right: 16px;
  padding: 6px 12px;
  background: #000b;
  color: white;
  pointer-events: none;
}
.extra-hud {
  position: fixed;
  right: 4vw;
  top: 12vh;
  width: min(25vw, 240px);
  max-height: 50vh;
  overflow: hidden;
  pointer-events: none;
}
.firing {
  position: fixed;
  right: 4vw;
  top: 4vh;
  background: var(--cv-surface, #102336ed);
  border-radius: var(--cv-radius, 0);
  padding: 6px 12px;
  color: var(--cv-accent, #ffda87);
  pointer-events: none;
}
.reticle {
  position: fixed;
  inset: 0;
  margin: auto;
  width: 17px;
  height: 17px;
  pointer-events: none;
  background:
    linear-gradient(white, white) center/100% 2px no-repeat,
    linear-gradient(white, white) center/2px 100% no-repeat;
  filter: drop-shadow(0 1px 1px #12172a);
}
.hotbar {
  pointer-events: none;
  display: flex;
  position: fixed;
  left: 50%;
  transform: translateX(-50%);
  bottom: 4px;
  gap: 0;
  background: var(--cv-surface, #181822bb);
  border-radius: var(--cv-radius, 0);
  padding: 2px;
  box-shadow: 0 0 0 2px #15151c;
}
.hands b {
  position: absolute;
  bottom: 2px;
  right: 4px;
  text-shadow: 0 1px 3px black;
  font-size: 14px;
}
.hotbar strong {
  position: absolute;
  bottom: calc(100% + 10px);
  left: 50%;
  transform: translateX(-50%);
  white-space: nowrap;
  text-shadow: 0 2px 4px #081829;
  background: #17132380;
  padding: 4px 12px;
}
.hotbar span {
  box-sizing: border-box;
  width: var(--slot);
  height: var(--slot);
  background: var(--cv-slot, #15162244);
  box-shadow:
    inset 2px 2px #c9c9cd99,
    inset -2px -2px #848489cc;
  text-shadow: 1px 1px #111;
  border-radius: var(--cv-radius, 0);
  position: relative;
  font: bold 11px system-ui;
  padding: 3px;
}
.hotbar [aria-current='true'] {
  outline: 3px solid var(--cv-accent, #fff);
  box-shadow:
    inset 0 0 0 2px #98989f,
    0 0 0 5px #171722;
  z-index: 1;
  background: #fff2;
  animation: select 0.12s steps(2);
}
@keyframes select {
  from {
    transform: translateY(-4px);
  }
}
.hands strong {
  bottom: calc(100% + var(--slot) + 36px);
}
.cube {
  display: block;
  position: relative;
  width: 32px;
  height: 36px;
  margin: auto;
  background: currentColor;
  background-size: 100% 100%;
  image-rendering: pixelated;
  clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
}
.cube::after,
.cube::before {
  content: '';
  position: absolute;
  inset: 0;
  background: #0004;
  clip-path: polygon(50% 50%, 100% 25%, 100% 75%, 50% 100%);
}
.cube::before {
  background: #fff4;
  clip-path: polygon(50% 0, 100% 25%, 50% 50%, 0 25%);
}
.hotbar .cube {
  position: absolute;
  inset: 0;
  width: 66%;
  height: 74%;
}

.emotes {
  display: grid;
  gap: calc(3 * var(--unit));
}
.gesture {
  position: fixed;
  top: 12%;
  left: 50%;
  transform: translateX(-50%);
  padding: 0.4em 0.8em;
  background: #101321dd;
  color: white;
  font-size: clamp(16px, 3vh, 30px);
  pointer-events: none;
}
.night {
  filter: brightness(0.55) hue-rotate(18deg);
}
.session {
  position: fixed;
  display: flex;
  max-width: calc(92vw / var(--scale));
  line-height: 1.4;
  font-size: 14px;
  overflow-wrap: anywhere;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  width: 400px;
  box-sizing: border-box;
  max-height: calc(94dvh / var(--scale));
  overflow: auto;
  padding: 16px;
  flex-direction: column;
  flex-wrap: nowrap;
  align-items: stretch;
  gap: 10px;
  text-align: center;
  color: white;
}
.session.overlay.configuring {
  width: 100%;
  max-width: none;
  max-height: calc(100dvh / var(--menu-scale));
  padding: 0;
  box-shadow: none;
}
.overlay > strong {
  font-weight: bold;
  font-size: 24px;
}
.session p {
  margin: 0 6px;
}
.game-dialog.world-overview {
  width: calc(434 * var(--unit));
}
.world-overview :deep(.dialog-content) {
  display: flex;
  flex-direction: column;
}
.world-options {
  display: flex;
  flex-direction: column;
  min-height: 0;
  gap: 0.65em;
}
.world-options label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.3em 1em;
  flex-wrap: wrap;
  color: #ffe297;
}
.world-options select {
  flex: 1 1 11em;
  margin-left: auto;
  min-width: 0;
  max-width: 14em;
  font: inherit;
  padding: 0.25em 0.5em;
  color: white;
  background: #101019;
  border: 2px solid #aaa9b4;
  cursor: pointer;
}
.world-options select:disabled {
  color: #bcc0cd;
  cursor: default;
}
.world-options > small {
  color: #ffce92;
}
.pause-options {
  display: grid;
  gap: 12px;
  text-align: center;
}
.pause-options button {
  font: inherit;
}
.save-status {
  position: absolute;
  clip-path: inset(50%);
  width: 1px;
  height: 1px;
  overflow: hidden;
}
.session.expanded:has(.compact:not(.creative)) {
  width: min(510px, calc(96dvw / var(--scale)));
}
.session.overlay:not(.expanded, .configuring) {
  background: #09091699;
  box-shadow: 0 0 0 100vmax #09091699;
  text-shadow: 2px 2px #17151a;
}
.session.expanded {
  display: block;
  width: min(934px, calc(96dvw / var(--scale)));
  padding: 20px;
  text-align: left;
  background: var(--cv-surface, #c7c7c7);
  border-radius: var(--cv-radius, 0);
  border: 3px solid #13141a;
  box-shadow:
    inset 4px 4px white,
    inset -4px -4px #58585e,
    0 0 0 100vmax #09091688;
  text-shadow: none;
}

.key-index {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}
.session.expanded:has(.creative-browser, .survival-sheet) {
  --panel-width: 195px;
  --panel-height: 192px;
  width: var(--panel-width);
  max-width: none;
  max-height: none;
  padding: 0;
  border: 0;
  border-radius: 0;
  overflow: visible;
  background: transparent;
  box-shadow: 0 0 0 100vmax #0009;
  zoom: min(
    calc(var(--scale) * 2),
    tan(atan2(94dvw, var(--panel-width))),
    tan(atan2(95dvh, var(--panel-height)))
  );
}
@media (min-height: 850px) {
  .session.expanded:has(.creative-browser, .survival-sheet) {
    zoom: min(
      calc(var(--scale) * 3),
      tan(atan2(94dvw, var(--panel-width))),
      tan(atan2(95dvh, var(--panel-height)))
    );
  }
}
.session.expanded:has(.survival-sheet) {
  --panel-width: 176px;
  --panel-height: 166px;
}
.session.expanded:has(.survival-sheet.six-rows) {
  --panel-height: 220px;
}
.session.expanded:has(.survival-sheet .recipe-book) {
  --panel-width: 358px;
  box-sizing: border-box;
  padding-left: 182px;
}
.offhand-hud {
  position: absolute;
  right: calc(100% + var(--slot) / 5);
  bottom: 0;
  display: grid;
  place-items: center;
  height: 100%;
  aspect-ratio: 29/24;
  background: var(--pack-offhand_left) center/100% 100% no-repeat;
}
.hotbar .offhand-hud .cube {
  width: 60%;
  height: 75%;
  margin: auto;
}
</style>
