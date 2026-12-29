<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref, watch } from 'vue'
import url from './generated/gpu_bg.wasm?url'
import init, { open_scene, type Scene } from './generated/gpu.js'

const canvas = ref<HTMLCanvasElement>()
const error = ref('')
const ready = ref(false)
let scene: Scene | undefined
let timeout: number
const stage = ref<HTMLElement>()
const angle = ref(32)
const fullscreen = ref(false)
const plan = ref('')
const note = ref('')
let dpi: MediaQueryList
let observer: ResizeObserver
let frame = 0

function redraw() {
  cancelAnimationFrame(frame)
  frame = requestAnimationFrame(() => {
    const el = canvas.value
    if (!el || !scene || error.value) return
    const w = Math.round(el.clientWidth * devicePixelRatio)
    const h = Math.round(el.clientHeight * devicePixelRatio)
    if (!w || !h) {
      ready.value = false
      return
    }
    try {
      scene.draw(w, h, angle.value)
      ready.value = true
    } catch (e) {
      error.value = String(e)
    }
  })
}
watch(angle, redraw)
function resolution() {
  dpi?.removeEventListener('change', resolution)
  dpi = matchMedia('(resolution: ' + devicePixelRatio + 'dppx)')
  dpi.addEventListener('change', resolution)
  redraw()
}
function resized() {
  fullscreen.value = document.fullscreenElement === stage.value
  redraw()
}
async function toggle() {
  note.value = ''
  try {
    if (fullscreen.value) await document.exitFullscreen()
    else await stage.value?.requestFullscreen()
  } catch {
    note.value = '浏览器未允许全屏'
  }
}

onMounted(async () => {
  observer = new ResizeObserver(redraw)
  observer.observe(canvas.value!)
  document.addEventListener('fullscreenchange', resized)
  resolution()
  try {
    if (!window.isSecureContext) throw new Error('WebGPU 需要 HTTPS 或本机环境')
    if (!('gpu' in navigator && navigator.gpu)) throw new Error('浏览器未提供 WebGPU')
    timeout = window.setTimeout(() => {
      error.value = '连接 WebGPU 设备超时'
    }, 12000)
    await init({ module_or_path: url })
    if (!canvas.value || error.value) return
    const next = await open_scene(canvas.value)
    if (!canvas.value || error.value) return next.free()
    scene = next
    plan.value = scene.dependencies()
    redraw()
  } catch (e) {
    error.value = String(e)
  } finally {
    clearTimeout(timeout)
  }
})
onBeforeUnmount(() => {
  clearTimeout(timeout)
  observer.disconnect()
  dpi.removeEventListener('change', resolution)
  document.removeEventListener('fullscreenchange', resized)
  cancelAnimationFrame(frame)
  scene?.free()
})
</script>
<template>
  <div class="title">
    <h2>渲染实验室</h2>
    <small>WGPU　/　WEBGPU</small>
  </div>
  <div ref="stage" class="stage" v-show="!error">
    <canvas ref="canvas" aria-label="灯塔岛" />
    <div class="controls">
      <label
        >视角 <input type="range" min="0" max="360" v-model.number="angle" /> {{ angle }}°</label
      >
      <button @click="toggle">{{ fullscreen ? '退出全屏' : '全屏' }}</button>
    </div>
    <small v-if="note">{{ note }}</small>
  </div>
  <p v-if="error" role="alert">{{ error }}。请检查图形加速，或返回主菜单。</p>
  <p v-else role="status">{{ ready ? '灯塔岛 · 已呈现' : '正在准备画面…' }}</p>
  <details v-if="ready && !error">
    <summary>渲染阶段 · 读取 → 写入</summary>
    <pre>{{ plan }}</pre>
  </details>
</template>
<style scoped>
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
