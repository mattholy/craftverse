<script setup lang="ts">
import { onMounted, onBeforeUnmount, ref } from 'vue'
import url from './generated/gpu_bg.wasm?url'
import init, { open_scene, type Scene } from './generated/gpu.js'

const canvas = ref<HTMLCanvasElement>()
const error = ref('')
const ready = ref(false)
let scene: Scene | undefined
let timeout: number

onMounted(async () => {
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
    scene.draw()
    ready.value = true
  } catch (e) {
    error.value = String(e)
  } finally {
    clearTimeout(timeout)
  }
})
onBeforeUnmount(() => {
  clearTimeout(timeout)
  scene?.free()
})
</script>
<template>
  <h2>渲染实验室</h2>
  <canvas ref="canvas" aria-label="测试几何" v-show="!error" />
  <p v-if="error" role="alert">{{ error }}。请检查图形加速，或返回主菜单。</p>
  <p v-else role="status">{{ ready ? 'wgpu · 已呈现' : '正在连接图形设备…' }}</p>
</template>
<style scoped>
canvas {
  position: static;
  display: block;
  width: 100%;
  height: auto;
}
p {
  color: #ffda87;
  overflow-wrap: anywhere;
}
</style>
