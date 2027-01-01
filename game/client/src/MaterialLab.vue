<script setup lang="ts">
import { t, msg, failure, type Message } from './i18n'
import { shallowRef, onMounted, onBeforeUnmount, ref, watch } from 'vue'
import url from './generated/gpu_bg.wasm?url'
import init, { Materials, open_materials, type MaterialScene } from './generated/gpu.js'

const canvas = ref<HTMLCanvasElement>()
const error = shallowRef<Message>()
const ready = ref(false)
const notice = shallowRef<Message>()
const textureName = 'lab:block:grass'
const swapping = ref(false)
const keys = ref('')
const missing = ref('')
const plan = ref('')
let world: Materials | undefined
let generation = 0
let scene: MaterialScene | undefined
let timeout: number
const angle = ref(25)
const tilt = ref(32)
const extent = ref(3)
const focus = ref<[number, number, number]>([6.5, 0, 1.5])
let observer: ResizeObserver
let frame = 0
let dpr = typeof devicePixelRatio === 'number' ? devicePixelRatio : 1
let dprTimer = 0
let dpi: MediaQueryList

function redraw() {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    const el = canvas.value
    if (!el || !scene || error.value) return
    const scale = devicePixelRatio
    if (scale !== dpr) {
      resolution()
      return
    }
    const w = Math.round(el.clientWidth * scale)
    const h = Math.round(el.clientHeight * scale)
    if (!w || !h) {
      ready.value = false
      return
    }
    if (el.width !== w) el.width = w
    if (el.height !== h) el.height = h
    try {
      scene.view(angle.value, tilt.value, extent.value, ...focus.value)
      scene.draw(w, h)
      ready.value = true
    } catch (e) {
      fail(e)
    }
  })
}
watch([angle, tilt, extent], redraw)
function resolution() {
  dpi?.removeEventListener('change', resolution)
  dpr = devicePixelRatio
  dpi = matchMedia('(resolution: ' + dpr + 'dppx)')
  dpi.addEventListener('change', resolution)
  redraw()
}
function resized() {
  if (devicePixelRatio !== dpr) {
    resolution()
    return
  }
  redraw()
}
function near() {
  angle.value = 90
  tilt.value = 35
  extent.value = 0.8
  focus.value = [7.5, 0, 1]
}
function far() {
  angle.value = 270
  // At 384 CSS pixels high the two top faces span ~6.3 pixels for 16
  // texels, while the vertical faces still sample the base level.
  tilt.value = 3
  extent.value = 3.2
  focus.value = [0.5, 0, 7.5]
}
function overlap() {
  angle.value = 90
  tilt.value = 8
  extent.value = 1.4
  focus.value = [8.5, 0, 5]
}

function release() {
  generation++
  swapping.value = false
  clearTimeout(timeout)
  cancelAnimationFrame(frame)
  scene?.free()
  scene = undefined
  ready.value = false
}
function fail(message: unknown) {
  release()
  error.value = failure(message)
}
async function swap(width: number, height: number, pixels: Uint8Array) {
  if (!world || !scene || !ready.value || swapping.value) return
  const current = scene
  const attempt = generation
  swapping.value = true
  notice.value = undefined
  let candidate: Materials | undefined
  try {
    candidate = world.replacing(textureName, width, height, pixels)
    const upload = await current.prepare(candidate)
    if (generation !== attempt) return upload.free()
    current.commit(upload)
    world.free()
    world = candidate
    candidate = undefined
    notice.value = msg('material.replaced', { name: textureName })
    redraw()
  } catch (e) {
    if (generation !== attempt) return
    const reason = failure(e)
    notice.value = msg('material.failed', { reason: candidate ? msg('errors.upload') : reason })
  } finally {
    candidate?.free()
    if (generation === attempt) swapping.value = false
  }
}
function replace() {
  const pixels = new Uint8Array(8 * 8 * 4)
  for (let i = 0; i < 64; i++) {
    const c = (Math.floor(i / 8) + (i % 8)) % 2 ? [224, 138, 44] : [247, 176, 74]
    pixels.set([...c, 255], i * 4)
  }
  swap(8, 8, pixels)
}
function badReplace() {
  swap(4, 4, new Uint8Array(64))
}
onMounted(() => {
  observer = new ResizeObserver(redraw)
  observer.observe(canvas.value!)
  window.addEventListener('resize', resized)
  dprTimer = window.setInterval(() => {
    if (devicePixelRatio !== dpr) resolution()
  }, 100)
  resolution()
  void connect()
})
onBeforeUnmount(() => {
  release()
  clearInterval(dprTimer)
  observer.disconnect()
  window.removeEventListener('resize', resized)
  dpi.removeEventListener('change', resolution)
  world?.free()
})

async function connect() {
  const attempt = ++generation
  let opening: MaterialScene | undefined
  error.value = undefined
  notice.value = undefined
  try {
    if (!window.isSecureContext) throw new Error('cv:secure')
    if (!('gpu' in navigator && navigator.gpu)) throw new Error('cv:unsupported')
    timeout = window.setTimeout(() => {
      fail('cv:timeout')
    }, 12000)
    await init({ module_or_path: url })
    if (!canvas.value || generation !== attempt) return
    world ??= new Materials()
    keys.value = world.keys()
    missing.value = world.missing()
    const next = await open_materials(canvas.value, world)
    opening = next
    if (!canvas.value || generation !== attempt) return
    next.on_lost((detail) => {
      if (generation === attempt) fail('cv:materialsLost:' + detail)
    })
    const upload = await next.prepare(world)
    if (generation !== attempt) return upload.free()
    next.commit(upload)
    scene = next
    opening = undefined
    plan.value = next.dependencies()
    redraw()
  } catch (e) {
    if (generation === attempt) fail(e)
  } finally {
    opening?.free()
    if (generation === attempt) clearTimeout(timeout)
  }
}
</script>
<template>
  <div class="title">
    <h2>{{ t('material.title') }}</h2>
    <small>WGPU　/　WEBGPU</small>
  </div>
  <div class="stage" v-show="!error">
    <canvas ref="canvas" :aria-label="t('material.canvas')" />
    <div class="controls">
      <label
        >{{ t('gpu.angle') }} <input type="range" min="0" max="360" v-model.number="angle" />
        {{ angle }}°</label
      >
      <button @click="near">{{ t('material.near') }}</button>
      <button @click="far">{{ t('material.far') }}</button>
      <button @click="overlap">{{ t('material.overlap') }}</button>
      <button :disabled="!ready || swapping" @click="replace">{{ t('material.replace') }}</button>
      <button :disabled="!ready || swapping" @click="badReplace">
        {{ t('material.invalid') }}
      </button>
    </div>
  </div>
  <div v-if="error" class="failure">
    <p role="alert">{{ t(error) }}</p>
    <button @click="connect">{{ t('gpu.reconnect') }}</button>
  </div>
  <div v-else class="title">
    <p role="status">{{ t(ready ? 'material.ready' : 'gpu.preparing') }}</p>
  </div>
  <p v-if="notice" role="status" class="notice">{{ t(notice) }}</p>
  <details v-if="!error">
    <summary>{{ t('material.keys') }}</summary>
    <pre data-testid="keys">{{ keys }}</pre>
    <pre data-testid="missing">{{
      t('material.missing', { names: missing || t('material.none') })
    }}</pre>
  </details>
  <details v-if="ready && !error">
    <summary>{{ t('gpu.plan') }}</summary>
    <pre data-testid="plan">{{ plan }}</pre>
  </details>
</template>
<style scoped>
.failure {
  margin-bottom: 20px;
}
.notice {
  color: #ffda87;
}
details {
  margin-bottom: 18px;
  color: #b6cbce;
  font-size: 14px;
}
summary {
  cursor: pointer;
}
pre {
  white-space: pre-wrap;
  line-height: 1.7;
}
.title,
.controls,
label {
  display: flex;
  align-items: center;
  gap: 12px;
}
.title {
  justify-content: space-between;
  margin-bottom: 16px;
}
h2 {
  margin: 0;
}
small {
  color: #adc8c9;
  font: 13px monospace;
}
.stage {
  position: relative;
  background: #152339;
}
canvas {
  position: static;
  display: block;
  width: 100%;
  /* Integer CSS size keeps the compositor from resampling the backing store. */
  height: 384px;
}
.controls {
  position: absolute;
  bottom: 14px;
  left: 14px;
  right: 14px;
  display: flex;
  flex-wrap: wrap;
  gap: 8px;
}
label,
button {
  padding: 8px 12px;
  background: #101e36de;
  font: 14px monospace;
  color: #fff5d9;
  box-shadow: none;
}
button:hover,
button:focus-visible {
  background: #ffda87;
  color: #182737;
}
input {
  accent-color: #ffda87;
  width: clamp(60px, 13vw, 180px);
}
p {
  color: #ffda87;
  overflow-wrap: anywhere;
}
</style>
