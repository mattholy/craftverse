<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, shallowRef } from 'vue'
import { Controls, bindControls } from './controls'
import type { Settings } from './settings'
import { failure, t, type Message } from './i18n'
import { readWorld, type World } from './worlds'
import type { Scene, Play } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'

const props = defineProps<{ world: World; settings: Settings; usingPad: boolean }>()
const emit = defineEmits<{ leave: [] }>()
const stage = ref<'resources' | 'world' | 'spawn' | 'playing'>('resources')
const error = shallowRef<Message>()
const canvas = ref<HTMLCanvasElement>()
// Keep the back action available after renderer failure until the screen closes.
const screen = new AbortController()
const life = new AbortController()
const { signal } = life
let scene: Scene | undefined
let timer = 0
const locked = ref(false)
const lockError = ref(false)
let yaw = 0
let pitch = -0.48
let previous = 0
let host: Play | undefined
let remainder = 0
let flight = false
let edits = 0
function ownsMouse() {
  return document.pointerLockElement === canvas.value
}
async function capture() {
  if (stage.value !== 'playing' || signal.aborted || ownsMouse()) return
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
  const { look, movement } = controls.poll(navigator)
  const factor = controls.source === 'gamepad' ? dt * 0.028 : 0.0025
  if (look[0] || look[1]) {
    yaw = (yaw + look[0] * factor) % (2 * Math.PI)
    pitch = Math.max(-1.56, Math.min(1.56, pitch - look[1] * factor))
  }
  remainder += dt * 60
  flight ||= controls.takeFlight()
  while (host && remainder >= 1) {
    host.step(yaw, movement[0], movement[1], controls.rise, controls.descend, flight)
    flight = false
    remainder--
  }
  for (const place of controls.takeEdits()) {
    if (host?.edit(yaw, pitch, place, 7)) {
      edits++
      scene?.terrain_blocks(host)
    }
  }
  draw()
  if (!signal.aborted) frame = requestAnimationFrame(tick)
}
function pause() {
  if (stage.value !== 'playing' || signal.aborted) return
  paused.value = true
  stop()
}
function resume() {
  if (signal.aborted) return
  paused.value = false
  controls.suspend()
  flight = false
  remainder = 0
  previous = performance.now()
  dispose = bindControls(window, controls, ownsMouse)
  frame = requestAnimationFrame(tick)
}
function toggle() {
  if (stage.value !== 'playing' || error.value) leave()
  else if (paused.value) resume()
  else pause()
}
function release() {
  stop()
  life.abort()
  clearTimeout(timer)
  host?.free()
  host = undefined
  scene?.free()
  scene = undefined
}
function fail(e: unknown) {
  if (signal.aborted) return
  release()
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
    el.dataset.eye = eye.join(',')
    el.dataset.flying = String(host.flying())
    const target = host.target(yaw, pitch)
    el.dataset.target = target.join(',')
    el.dataset.edits = String(edits)
    scene.first_person(w, h, eye, target, yaw, pitch)
    el.dataset.view = [yaw, pitch].join(',')
  } catch (e) {
    fail(e)
  }
}
function leave() {
  emit('leave')
}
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
    await gpu.default({ module_or_path: bytes })
    signal.throwIfAborted()
    stage.value = 'world'
    await readWorld(props.world)
    signal.throwIfAborted()
    stage.value = 'spawn'
    const next = await gpu.open_scene(canvas.value!)
    if (signal.aborted) return next.free()
    scene = next
    scene.on_lost((detail) => fail('cv:lost:' + detail))
    host = new gpu.Play(BigInt(props.world.seed), props.world.mode === 'creative')
    scene.terrain_blocks(host)
    clearTimeout(timer)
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
  window.addEventListener('pagehide', leave, { signal })
  window.addEventListener('cv-pause', toggle, { signal })
  window.addEventListener('blur', pause, { signal })
  window.addEventListener('gamepaddisconnected', pause, { signal })
  document.addEventListener(
    'visibilitychange',
    () => {
      if (document.hidden) pause()
    },
    { signal },
  )
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.code === 'Escape' && !e.repeat) {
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
    :class="{ night: world.night }"
    :aria-label="world.name"
  ></canvas>
  <i v-if="!error && !paused && stage === 'playing'" class="reticle" aria-hidden="true"></i>
  <div
    v-show="!locked || paused || error"
    class="session"
    :data-stage="error ? 'failed' : stage"
    :data-paused="paused"
  >
    <strong>{{ world.name }}</strong>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <p v-else role="status">{{ t(`menu.${stage}`) }}</p>
    <template v-if="!error && stage === 'playing'">
      <p v-if="lockError" role="alert">{{ t('settings.lockError') }}</p>
      <p>{{ t(usingPad ? 'settings.padGame' : 'settings.keysGame') }}</p>
      <button class="quiet" @click="toggle">
        {{ t(paused ? 'settings.resume' : 'settings.pause') }}
      </button>
    </template>
    <button @click="leave">
      {{ t(stage === 'playing' || error ? 'menu.exit' : 'menu.cancel') }}
    </button>
  </div>
</template>
<style scoped>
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
.session button {
  margin: 0 12px 8px 0;
}
.night {
  filter: brightness(0.55) hue-rotate(18deg);
}
.session {
  width: min(350px, 64vw);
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
