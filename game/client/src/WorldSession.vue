<script setup lang="ts">
import { Soundscape, sounds } from './sound'
import { applyDefaultTiles } from './defaultTiles'
import { openPlay, presentation } from './games'

import { computed, watch, onMounted, onBeforeUnmount, ref, shallowRef } from 'vue'
import { Controls, bindControls } from './controls'
import { directions, type Settings } from './settings'
import { failure, t, type Message } from './i18n'
import { selectedTheme } from './ui/theme'
import UiPanel from './ui/UiPanel.vue'
import { createUi, type View } from './ui/host'
import Inventory from './Inventory.vue'
import { type PersonalItems, restore } from './checkpoint'
import { digest } from './storage'
import { persist } from './quota'
import { Saves } from './saves'
import { loadIdentities } from './identity/vault'
import { assertLocation, occupy, readWorld, type World } from './worlds'
import type { Scene, Play } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'

const props = defineProps<{ world: World; settings: Settings; usingPad: boolean }>()
const emit = defineEmits<{ leave: [] }>()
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
const icons = shallowRef<(string | undefined)[]>([])
const colors = ref<string[]>([])
const slots = ref([0, 1, 2, 3, 4, 5, 6, 7, 8])
const selected = ref(0)
const inventory = ref(false)
const hidden = ref(false)
const progress = ref(0)
type Policy = 'base' | 'adventure' | 'spectator' | 'hardcore'
const mode = ref<Policy>('base')
const modes = ref<Policy[]>([])
const legacyNight = ref(false)
const hasPorts = ref(false)
const hasFauna = ref(false)
function changeMode(event: Event) {
  const el = event.currentTarget as HTMLSelectElement
  const name = el.value as Policy
  if (
    host &&
    (name !== 'hardcore' || window.confirm(t('fieldMap.confirmHard'))) &&
    host.command(host.epoch(), JSON.stringify({ mode: name })) === 'ok'
  ) {
    mode.value = name
    saves?.mark()
  }
  el.value = mode.value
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
function interact(place: boolean) {
  if (!host) return
  if (
    place &&
    host.command(
      host.epoch(),
      JSON.stringify({ verb: 'use', yaw, pitch, slot: selected.value }),
    ) === 'ok'
  ) {
    saves?.mark()
    refresh()
    return
  }
  const item = creative ? items[slots.value[selected.value]!]! : String(selected.value)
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
const label = (id: number) => ui.name(items[id]!)
function cycle(delta: number) {
  saves?.mark()
  const count = creative ? 9 : hands.value.length
  selected.value = (selected.value + count + (delta % count)) % count
}
function openInventory() {
  if (paused.value) return
  pause()
  refresh()
  if (!dead.value) inventory.value = true
}
function choose(id: number) {
  saves?.mark()
  slots.value[selected.value] = id
  resume()
}
const actions: Record<string, string> = {
  KeyJ: 'trial',
  KeyU: 'insert',
  KeyO: 'extract',
  KeyR: 'use',
  KeyV: 'strike',
  KeyB: 'shoot',
  KeyH: 'tame',
  KeyG: 'breed',
  KeyT: 'trade',
}
function shortcut(e: KeyboardEvent) {
  if (e.repeat || stage.value !== 'playing' || error.value) return
  if (inventory.value) {
    if (e.code === 'Escape') {
      e.preventDefault()
      resume()
    }
    return
  }
  if (paused.value) return
  const verb = actions[e.code]
  if (host && verb && !directions.some((k) => props.settings[k] === e.code)) {
    e.preventDefault()
    const ok =
      host.command(host.epoch(), JSON.stringify({ verb, yaw, pitch, slot: selected.value })) ===
      'ok'
    if (ok) saves?.mark()
    refresh()
    notice.value = { key: ok ? 'fieldMap.used' : 'survival.rejected' }
    until = performance.now() + 1200
    return
  }
  if (e.code === 'F1') {
    e.preventDefault()
    hidden.value = !hidden.value
  }
  if (
    e.code === 'Tab' ||
    (e.code === 'KeyE' && !directions.some((k) => props.settings[k] === e.code))
  ) {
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
    dead.value ||
    exiting.value ||
    error.value ||
    inventory.value ||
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
    lockError.value = true
  }
}
function lockChanged() {
  const wasLocked = locked.value
  locked.value = ownsMouse()
  if (locked.value) {
    controls.suspend()
    if (paused.value) document.exitPointerLock()
  } else if (wasLocked) pause()
}
const paused = ref(false)
const controls = new Controls(props.settings)
let dispose: (() => void) | undefined
let frame = 0
function stop() {
  sound?.stop()
  if (ownsMouse()) document.exitPointerLock()
  cancelAnimationFrame(frame)
  dispose?.()
  dispose = undefined
  controls.suspend()
}
function tick(now: number) {
  if (signal.aborted || paused.value) return
  const dt = Math.min(0.08, Math.max(0, (now - previous) / 1000))
  previous = now
  const { look, movement, dig } = controls.poll(navigator)
  if (controls.inventory) {
    openInventory()
    return
  }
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
  if (now > until) notice.value = undefined
  // A release and a new press can both arrive between rendered frames.
  const presses = controls.takeEdits()
  if (!creative && (!dig || presses.includes(false))) {
    released = true
    if (notice.value?.key === 'survival.mining') {
      host?.command(host.epoch(), '"cancel"')
      notice.value = undefined
    }
  }
  remainder += dt * 60
  flight ||= controls.takeFlight()
  while (host && remainder >= 1) {
    if (host.step(yaw, movement[0], movement[1], controls.rise, controls.descend, flight))
      saves?.mark()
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
  progress.value = host?.kiln_progress() ?? 0
  if (host) sound?.move(host.eye(), yaw, host.walking_surface())
  host?.stream()
  for (const place of presses) {
    if (creative || place) interact(place)
  }
  draw()
  if (!signal.aborted) frame = requestAnimationFrame(tick)
}
function pause() {
  if (stage.value !== 'playing' || signal.aborted) return
  host?.command(host.epoch(), '"cancel"')
  notice.value = undefined
  paused.value = true
  stop()
}
function resume() {
  if (signal.aborted || error.value || exiting.value) return
  refresh()
  if (dead.value) {
    paused.value = true
    return
  }
  inventory.value = false
  paused.value = false
  sound?.start()
  controls.suspend()
  flight = false
  remainder = 0
  previous = performance.now()
  dispose = bindControls(window, controls, ownsMouse)
  frame = requestAnimationFrame(tick)
}
function toggle() {
  if (stage.value !== 'playing' || error.value) leave()
  else if (dead.value) return
  else if (paused.value) resume()
  else pause()
}
function release() {
  stop()
  ui?.registry.clear()
  life.abort()
  clearInterval(autosave)
  clearTimeout(timer)
  if (host)
    window.dispatchEvent(new CustomEvent('cv-release', { detail: Array.from(host.close()) }))
  host?.free()
  host = undefined
  scene?.free()
  scene = undefined
}
function fail(e: unknown) {
  if (signal.aborted) return
  if (stage.value === 'playing') {
    // A lost device must not take the unsaved CPU journal with it.
    inventory.value = false
    pause()
    scene?.free()
    scene = undefined
  } else release()
  error.value = failure(e)
}
function draw() {
  const el = canvas.value
  if (!scene || !el || !host) return
  const w = Math.round(el.clientWidth * devicePixelRatio)
  const h = Math.round(el.clientHeight * devicePixelRatio)
  if (!w || !h) return
  if (el.width !== w) el.width = w
  if (el.height !== h) el.height = h
  try {
    const eye = host.eye()
    el.dataset.stream = host.pressure().join(',')
    el.dataset.eye = eye.join(',')
    el.dataset.flying = String(host.flying())
    const target = host.target(yaw, pitch)
    el.dataset.target = target.join(',')
    el.dataset.edits = String(edits)
    el.dataset.render = scene.first_person(w, h, host, target, yaw, pitch).join(',')
    el.dataset.wasm = String(memory?.buffer.byteLength)
    el.dataset.view = [yaw, pitch].join(',')
  } catch (e) {
    fail(e)
  }
}
watch(saveStatus, (status) => {
  if (status === 'failed') {
    inventory.value = false
    pause()
  }
})
async function save(exit: boolean) {
  if (exiting.value) return false
  if (host && saves && stage.value === 'playing') {
    inventory.value = false
    pause()
    exiting.value = true
    try {
      // Finish an in-flight autosave, then flush any input it did not include.
      do {
        if (!(await saves.save())) return false
      } while (saves.status.value === 'dirty' && !signal.aborted)
    } finally {
      exiting.value = false
    }
  }
  if (exit) emit('leave')
  return true
}
const leave = () => save(true)
defineExpose({ leave })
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
    if (!props.world.folder) void persist().then((ok) => (protectedStorage.value = ok))
    await occupy(props.world, signal)
    if (props.world.folder) throw new Error('cv:worldRead')
    await assertLocation(props.world)
    const storage = await readWorld(props.world)
    const player = 'player/' + ((await loadIdentities()).active?.publicKey ?? 'local')
    signal.throwIfAborted()
    stage.value = 'spawn'
    const next = await gpu.open_play(canvas.value!)
    if (signal.aborted) return next.free()
    scene = next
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
    const pack = presentation(host)
    sound = new Soundscape(sounds(pack.audio), props.settings.volume)
    ui = createUi(props.settings.trail, pack)
    hud = ui.registry.list('hud')
    theme = selectedTheme(props.settings.theme, pack.theme)
    if (theme.rejected.length) throw new Error('cv:uiInvalid')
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
      !host.bind_world('local:w' + props.world.id.replaceAll('-', ''))
    )
      throw new Error('cv:worldRead')
    if (saved) {
      yaw = saved.yaw
      pitch = saved.pitch
      slots.value = saved.slots
      selected.value = saved.selected
    }
    refresh()
    const policy = JSON.parse(host.command(host.epoch(), '"policies"'))
    modes.value = policy.options
    mode.value = policy.active
    hasPorts.value = host.command(host.epoch(), '"ports"') === 'yes'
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
  } catch (e) {
    fail(e)
  }
}
onMounted(() => {
  const { signal } = screen
  document.addEventListener('pointerlockchange', lockChanged, { signal })
  document.addEventListener(
    'pointerlockerror',
    () => {
      lockError.value = true
    },
    { signal },
  )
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
  window.addEventListener('cv-pause', toggle, { signal })
  window.addEventListener('blur', pause, { signal })
  window.addEventListener('gamepaddisconnected', pause, { signal })
  document.addEventListener(
    'visibilitychange',
    () => {
      if (document.hidden) {
        pause()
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
    v-if="creative && !hidden && !paused && !error && stage === 'playing'"
    class="hotbar"
    :style="theme.style"
    role="group"
    :aria-label="t('play.bar')"
  >
    <strong>{{ label(slots[selected]!) }}</strong>
    <span v-for="(id, i) in slots" :key="i" :aria-current="selected === i" :title="label(id)"
      ><i class="cube" :style="{ color: colors[id], backgroundImage: icons[id] }"></i
      >{{ i + 1 }}</span
    >
  </div>
  <div
    v-if="survival && !hidden && !paused && !error && stage === 'playing'"
    class="hotbar hands"
    :style="theme.style"
    role="group"
    :aria-label="t('bag.backpack')"
  >
    <strong>{{ notice ? t(notice) : held ? ui.name(held.item) : t('survival.hand') }}</strong>
    <span v-for="(stack, i) in hands" :key="i" :aria-current="selected === i">
      <template v-if="stack"
        ><i
          class="cube"
          :style="{
            color: colors[items.indexOf(stack.item)] ?? '#8cc9d6',
            backgroundImage: icons[items.indexOf(stack.item)],
          }"
        ></i
        ><b>{{ stack.durability ?? stack.count }}</b></template
      >
      {{ i + 1 }}
    </span>
  </div>
  <aside
    class="vitals"
    :aria-label="t('survival.status')"
    v-if="survival?.vitals && !hidden && !paused && !error && stage === 'playing'"
  >
    <template v-for="(value, key) in survival.vitals" :key="key">
      <label v-if="value" :class="key"
        >{{ t(`survival.${key}`) }} <meter :value="value[0]" :max="value[1]"></meter>
        {{ value[0] }} / {{ value[1] }}</label
      >
    </template>
    <small v-if="survival.growth && lifeState">{{
      t(lifeState.claimed ? 'survival.claimed' : 'survival.xp', {
        xp: lifeState.xp,
        target: survival.growth,
      })
    }}</small>
  </aside>
  <div
    v-show="(!locked && !hidden && !usingPad) || paused || error || stage !== 'playing'"
    class="session"
    :class="{ expanded: inventory }"
    :style="inventory ? theme.style : undefined"
    :data-theme="inventory ? theme.sources.surface : undefined"
    :data-stage="error ? 'failed' : stage"
    :data-paused="paused"
  >
    <Inventory
      v-if="inventory && host"
      :host="host"
      :ui="ui"
      :creative="creative"
      :colors="colors"
      :icons="icons"
      :palette="items"
      :using-pad="usingPad"
      @choose="choose"
      @close="resume"
      @change="saves?.mark()"
    />
    <template v-else>
      <strong>{{ world.name }}</strong>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <p v-else role="status">{{ t(`menu.${stage}`) }}</p>
      <p v-if="saveStatus === 'failed'" role="alert">
        {{ t(saves?.full.value ? 'errors.quota' : 'play.saveFailed') }}
      </p>
      <p v-else-if="saveStatus" aria-live="polite" :data-save="saveStatus">
        {{ t(`play.${saveStatus}`) }}
      </p>
      <small v-if="paused && !protectedStorage">{{ t('play.temporary') }}</small>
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
        <label v-if="paused && modes.length > 1"
          >{{ t('fieldMap.policy') }}
          <select :value="mode" :disabled="exiting || mode === 'hardcore'" @change="changeMode">
            <option v-for="name in modes" :key="name" :value="name">
              {{ t(`fieldMap.${name}`) }}
            </option>
          </select></label
        >
        <p v-if="lockError" role="alert">{{ t('settings.lockError') }}</p>
        <p>{{ t(usingPad ? 'settings.padGame' : 'settings.keysGame') }}</p>
        <p v-if="!creative">{{ t('survival.guide') }}</p>
        <small v-if="!usingPad && hasPorts">{{ t('fieldMap.use') }}</small>
        <small v-if="!usingPad && hasFauna">{{ t('fieldMap.creatures') }}</small>
        <p v-if="!creative">{{ t(usingPad ? 'bag.openPad' : 'bag.open') }}</p>
        <p v-if="creative">{{ t(usingPad ? 'play.pad' : 'play.keys') }}</p>
        <button class="quiet" :disabled="exiting" @click="toggle">
          {{ t(paused ? 'settings.resume' : 'settings.pause') }}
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
      <button :disabled="exiting" @click="leave">
        {{ t(stage === 'playing' ? 'play.exit' : error ? 'menu.exit' : 'menu.cancel') }}
      </button>
    </template>
  </div>
</template>
<style scoped>
.vitals {
  position: fixed;
  bottom: 5vh;
  left: 3vw;
  padding: 10px 14px;
  background: #0b192be0;
  pointer-events: none;
  font: 600 13px/1.65 system-ui;
  font-variant-numeric: tabular-nums;
}
.vitals label {
  display: grid;
  grid-template-columns: 5em minmax(36px, 6vw) 4em;
  gap: 8px;
  align-items: center;
}
.vitals meter {
  width: 100%;
}
.vitals meter::-webkit-meter-optimum-value {
  background: #80d7bb;
}
.health meter::-webkit-meter-optimum-value {
  background: #ff8378;
}
.hunger meter::-webkit-meter-optimum-value {
  background: #ffcd75;
}
.air meter::-webkit-meter-optimum-value {
  background: #82cfff;
}
@media (max-width: 1050px) {
  .vitals {
    bottom: calc(5vh + 110px);
  }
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
  bottom: 5vh;
  gap: 3px;
  background: var(--cv-surface, #0b192be0);
  border-radius: var(--cv-radius, 0);
  padding: 5px;
  box-shadow: 0 4px #081829;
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
  bottom: 115%;
  left: 50%;
  transform: translateX(-50%);
  white-space: nowrap;
  text-shadow: 0 2px 4px #081829;
  background: #112236c9;
  padding: 4px 12px;
}
.hotbar span {
  width: min(8vw, 48px);
  height: 48px;
  background: var(--cv-slot, #324458);
  border-radius: var(--cv-radius, 0);
  position: relative;
  font: bold 11px system-ui;
  padding: 3px;
}
.hotbar [aria-current='true'] {
  outline: 3px solid var(--cv-accent, #ffda87);
  background: #56667b;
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
  width: min(5vw, 32px);
}
.session.expanded {
  width: min(940px, 95vw);
  max-width: none;
  box-sizing: border-box;
  left: 50%;
  top: 50%;
  transform: translate(-50%, -50%);
  max-height: 94vh;
  background: var(--cv-surface, #102336fa);
  border-radius: var(--cv-radius, 0);
  box-shadow:
    0 8px #09172b,
    0 16px 64px #09172b80;
}
.session button {
  margin: 0 12px 8px 0;
}
.night {
  filter: brightness(0.55) hue-rotate(18deg);
}
.session {
  width: min(350px, 64vw);
  max-height: 80vh;
  overflow: auto;
  line-height: 1.5;
  position: fixed;
  top: 4vh;
  left: 4vw;
  background: #102336ed;
  max-width: 80vw;
  padding: 20px;
  overflow-wrap: anywhere;
}
</style>
