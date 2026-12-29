<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
defineProps<{ build: string }>()
const gpu = ref('检测中')
const adapter = ref('检测中')
const webgl2 = ref('检测中')
const storage = ref('检测中')
const gamepad = ref('')
const worker = typeof Worker !== 'undefined'
const isolated = window.crossOriginIsolated
// Inspect prototypes only. Opening diagnostics must never start a session.
function networkApi(check: () => string) {
  try {
    return check()
  } catch {
    return '访问受限'
  }
}
const transport = networkApi(() => {
  const api = window.WebTransport
  if (typeof api !== 'function') return '无接口'
  if (typeof api.prototype.createBidirectionalStream !== 'function') return '缺少双向流'
  if (!('datagrams' in api.prototype)) return '缺少数据报'
  return '接口已提供'
})
const rtc = networkApi(() => {
  const api = window.RTCPeerConnection
  if (typeof api !== 'function') return '无接口'
  return typeof api.prototype.createDataChannel === 'function' ? '接口已提供' : '缺少数据通道'
})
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
    const api = navigator as Navigator & {
      gpu?: {
        requestAdapter(): Promise<{
          info: { vendor?: string; architecture?: string; isFallbackAdapter?: boolean }
        } | null>
      }
    }
    const found = await api.gpu?.requestAdapter()
    gpu.value = found ? '可用' : '不可用'
    if (!found) adapter.value = '未取得'
    else {
      const { vendor, architecture, isFallbackAdapter } = found.info
      const name = [vendor, architecture].filter(Boolean).join('/') || '未知适配器'
      adapter.value = isFallbackAdapter ? '软件回退 · ' + name : name
    }
  } catch {
    gpu.value = '访问受限'
    adapter.value = '访问受限'
  }
  webgl2.value = document.createElement('canvas').getContext('webgl2') ? '可用' : '不可用'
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
    <dt>WebGPU 适配器</dt>
    <dd data-testid="adapter">{{ adapter }}</dd>
    <dt>WebGL2</dt>
    <dd>{{ webgl2 }}</dd>
    <dt>存储配额</dt>
    <dd>{{ storage }}</dd>
    <dt>Worker 接口</dt>
    <dd>{{ worker ? '可用' : '不可用' }}</dd>
    <dt>跨源隔离</dt>
    <dd>{{ isolated ? '已启用' : '未启用' }}</dd>
    <dt>手柄</dt>
    <dd>{{ gamepad }}</dd>
    <dt>独立服 · WebTransport</dt>
    <dd data-testid="transport">{{ transport }}</dd>
    <dt>好友房间 · WebRTC</dt>
    <dd data-testid="rtc">{{ rtc }}</dd>
  </dl>
  <p class="network-note">仅检查浏览器接口，尚未测试实际连接。</p>
  <p class="network-note">
    图形兼容：桌面 Chrome / Edge 以 WebGPU 渲染，不提供 WebGL2 场景渲染。无 WebGPU
    时渲染实验室退出并提示，仍可打开地形实验室。全屏被拒时铺满窗口；设备丢失后可重连并保留世界数据。
  </p>
</template>
<style scoped>
dl {
  display: grid;
  grid-template-columns: 1fr auto;
  line-height: 2;
  column-gap: 1em;
  margin-bottom: 0.5em;
}
.network-note {
  font-size: 0.875em;
  margin: 0 0 1.5em;
}
dd {
  margin: 0;
  text-align: right;
  color: #ffda87;
}
</style>
