<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
defineProps<{ build: string }>()
const gpu = ref('检测中')
const storage = ref('检测中')
const gamepad = ref('')
const worker = typeof Worker !== 'undefined'
const isolated = window.crossOriginIsolated
function refresh() {
  try {
    gamepad.value = !navigator.getGamepads
      ? '接口不可用'
      : Array.from(navigator.getGamepads()).some((p) => p?.connected)
        ? '已连接'
        : '未检测到设备'
  } catch {
    gamepad.value = '权限受限'
  }
}
onMounted(async () => {
  refresh()
  window.addEventListener('gamepadconnected', refresh)
  window.addEventListener('gamepaddisconnected', refresh)
  try {
    const { quota } = await navigator.storage.estimate()
    storage.value = quota === undefined ? '配额未知' : Math.round(quota / 1024 / 1024) + ' MiB'
  } catch {
    storage.value = '不可用'
  }
  try {
    const api = (navigator as Navigator & { gpu?: { requestAdapter(): Promise<unknown> } }).gpu
    gpu.value = (await api?.requestAdapter()) ? '可用' : '不可用'
  } catch {
    gpu.value = '访问受限'
  }
})
onUnmounted(() => {
  window.removeEventListener('gamepadconnected', refresh)
  window.removeEventListener('gamepaddisconnected', refresh)
})
</script>
<template>
  <p data-testid="probe">{{ build }}</p>
  <dl>
    <dt>WebGPU</dt>
    <dd>{{ gpu }}</dd>
    <dt>存储配额</dt>
    <dd>{{ storage }}</dd>
    <dt>Worker 接口</dt>
    <dd>{{ worker ? '可用' : '不可用' }}</dd>
    <dt>跨源隔离</dt>
    <dd>{{ isolated ? '已启用' : '未启用' }}</dd>
    <dt>手柄</dt>
    <dd>{{ gamepad }}</dd>
  </dl>
</template>
<style scoped>
dl {
  display: grid;
  grid-template-columns: 1fr auto;
  line-height: 2;
  margin-bottom: 2em;
}
dd {
  margin: 0;
  text-align: right;
  color: #ffda87;
}
</style>
