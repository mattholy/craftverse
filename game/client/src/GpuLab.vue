<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from 'vue'
import url from './generated/gpu_bg.wasm?url'
import init, { open_scene, Island, type Scene } from './generated/gpu.js'

const canvas = ref<HTMLCanvasElement>()
const error = ref('')
const ready = ref(false)
const lit = ref(true)
let world: Island | undefined
let generation = 0
let scene: Scene | undefined
let timeout: number
const stage = ref<HTMLElement>()
const angle = ref(32)
const fullscreen = ref(false)
const plan = ref('')
const expanded = ref(false)
let dpi: MediaQueryList
let observer: ResizeObserver
let frame = 0
let dpr = typeof devicePixelRatio === 'number' ? devicePixelRatio : 1
let dprTimer = 0

function redraw() {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    const el = canvas.value
    if (!el || !scene || error.value) return
    const scale = devicePixelRatio
    if (scale !== dpr) {
      dpr = scale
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
      scene.draw(w, h, angle.value)
      ready.value = true
    } catch (e) {
      fail(String(e))
    }
  })
}
watch(angle, redraw)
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
  fullscreen.value = document.fullscreenElement === stage.value
  redraw()
}
function exitExpanded(event: KeyboardEvent) {
  if (expanded.value) {
    event.preventDefault()
    expanded.value = false
  }
}
async function toggle() {
  if (expanded.value) {
    expanded.value = false
    return
  }
  try {
    if (fullscreen.value) await document.exitFullscreen()
    else await stage.value?.requestFullscreen()
  } catch {
    expanded.value = !fullscreen.value
  }
}

function release() {
  generation++
  clearTimeout(timeout)
  cancelAnimationFrame(frame)
  scene?.free()
  scene = undefined
  ready.value = false
}
function fail(message: string) {
  release()
  expanded.value = false
  error.value = message
  if (document.fullscreenElement === stage.value) void document.exitFullscreen().catch(() => {})
}
function switchLight() {
  if (!world || !scene) return
  lit.value = !lit.value
  world.illuminate(lit.value)
  scene.upload(world)
  redraw()
}
onMounted(() => {
  observer = new ResizeObserver(redraw)
  observer.observe(canvas.value!)
  window.addEventListener('resize', resized)
  document.addEventListener('fullscreenchange', resized)
  dprTimer = window.setInterval(() => {
    if (devicePixelRatio !== dpr) resolution()
  }, 100)
  resolution()
  void connect()
})

async function connect() {
  const attempt = ++generation
  error.value = ''
  try {
    if (!window.isSecureContext) throw new Error('WebGPU 需要 HTTPS 或本机环境')
    if (!('gpu' in navigator && navigator.gpu)) throw new Error('浏览器未提供 WebGPU')
    timeout = window.setTimeout(() => {
      fail('连接 WebGPU 设备超时')
    }, 12000)
    await init({ module_or_path: url })
    if (!canvas.value || generation !== attempt) return
    world ??= new Island()
    const next = await open_scene(canvas.value)
    if (!canvas.value || generation !== attempt) return next.free()
    scene = next
    next.on_lost((detail) => {
      if (generation === attempt) fail('图形设备已丢失，灯塔岛仍在内存中。' + detail)
    })
    next.upload(world)
    plan.value = scene.dependencies()
    redraw()
  } catch (e) {
    if (generation === attempt) fail(String(e))
  } finally {
    if (generation === attempt) clearTimeout(timeout)
  }
}
onBeforeUnmount(() => {
  release()
  clearInterval(dprTimer)
  observer.disconnect()
  window.removeEventListener('resize', resized)
  dpi.removeEventListener('change', resolution)
  document.removeEventListener('fullscreenchange', resized)
  world?.free()
})
</script>
<template>
  <div class="title">
    <h2>渲染实验室</h2>
    <small>WGPU　/　WEBGPU</small>
  </div>
  <div ref="stage" class="stage" :class="{ expanded }" v-show="!error" @keydown.esc="exitExpanded">
    <canvas ref="canvas" aria-label="灯塔岛" />
    <div class="controls">
      <label
        >视角 <input type="range" min="0" max="360" v-model.number="angle" /> {{ angle }}°</label
      >
      <button @click="toggle">
        {{ fullscreen ? '退出全屏' : expanded ? '退出铺满' : '全屏' }}
      </button>
    </div>
    <small v-if="expanded">浏览器未允许全屏，已铺满窗口</small>
  </div>
  <div v-if="error" class="failure">
    <p role="alert">{{ error }}</p>
    <p>
      请使用支持 WebGPU 的桌面 Chrome 或 Edge，检查图形加速后重试。不提供 WebGL2 场景渲染；仅支持
      WebGL2 时仍可打开地形实验室。
    </p>
    <button @click="connect">重新连接</button>
  </div>
  <div v-else class="title">
    <p role="status">{{ ready ? '灯塔岛 · 已呈现' : '正在准备画面…' }}</p>
    <button v-if="ready" @click="switchLight">{{ lit ? '熄灯' : '点灯' }}</button>
  </div>
  <details v-if="ready && !error">
    <summary>渲染阶段 · 读取 → 写入</summary>
    <pre>{{ plan }}</pre>
  </details>
</template>
<style scoped>
.failure {
  margin-bottom: 20px;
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
.title,
.controls {
  justify-content: space-between;
}
.title {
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
  height: clamp(240px, 53vh, 540px);
}
.expanded {
  position: fixed;
  inset: 0;
  z-index: 1;
}
.expanded small {
  position: absolute;
  top: 12px;
  left: 12px;
  padding: 8px;
  background: #101e36de;
}
.expanded canvas,
.stage:fullscreen canvas {
  height: 100%;
}
.controls {
  position: absolute;
  bottom: 14px;
  left: 14px;
  right: 14px;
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
