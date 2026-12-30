<script setup lang="ts">
import { msg, t, type Message } from './i18n'
import { shallowRef, onMounted, onUnmounted } from 'vue'
defineProps<{ build: string }>()
const gpu = shallowRef(msg('diagnostics.checking'))
const adapter = shallowRef(msg('diagnostics.checking'))
const webgl2 = shallowRef(msg('diagnostics.checking'))
const storage = shallowRef(msg('diagnostics.checking'))
const gamepad = shallowRef(msg('diagnostics.checking'))
const worker = typeof Worker !== 'undefined'
const isolated = window.crossOriginIsolated
// Inspect prototypes only. Opening diagnostics must never start a session.
function networkApi(check: () => Message) {
  try {
    return check()
  } catch {
    return msg('diagnostics.restricted')
  }
}
const transport = networkApi(() => {
  const api = window.WebTransport
  if (typeof api !== 'function') return msg('diagnostics.absent')
  if (typeof api.prototype.createBidirectionalStream !== 'function')
    return msg('diagnostics.stream')
  if (!('datagrams' in api.prototype)) return msg('diagnostics.datagrams')
  return msg('diagnostics.present')
})
const rtc = networkApi(() => {
  const api = window.RTCPeerConnection
  if (typeof api !== 'function') return msg('diagnostics.absent')
  return typeof api.prototype.createDataChannel === 'function'
    ? msg('diagnostics.present')
    : msg('diagnostics.channel')
})
function refresh() {
  try {
    gamepad.value = !navigator.getGamepads
      ? msg('diagnostics.noGamepad')
      : Array.from(navigator.getGamepads()).some((p) => p?.connected)
        ? msg('diagnostics.connected')
        : msg('diagnostics.disconnected')
  } catch {
    gamepad.value = msg('diagnostics.denied')
  }
}
onMounted(async () => {
  refresh()
  window.addEventListener('gamepadconnected', refresh)
  window.addEventListener('gamepaddisconnected', refresh)
  try {
    const { quota } = await navigator.storage.estimate()
    storage.value =
      quota === undefined
        ? msg('diagnostics.unknownQuota')
        : msg('diagnostics.quota', { size: Math.round(quota / 1024 / 1024) })
  } catch {
    storage.value = msg('diagnostics.unavailable')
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
    gpu.value = found ? msg('diagnostics.available') : msg('diagnostics.unavailable')
    if (!found) adapter.value = msg('diagnostics.none')
    else {
      const { vendor, architecture, isFallbackAdapter } = found.info
      const name =
        [vendor, architecture].filter(Boolean).join('/') || msg('diagnostics.unknownAdapter')
      adapter.value = isFallbackAdapter
        ? msg('diagnostics.software', { name })
        : msg('diagnostics.name', { name })
    }
  } catch {
    gpu.value = msg('diagnostics.restricted')
    adapter.value = msg('diagnostics.restricted')
  }
  webgl2.value = document.createElement('canvas').getContext('webgl2')
    ? msg('diagnostics.available')
    : msg('diagnostics.unavailable')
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
    <dd>{{ t(gpu) }}</dd>
    <dt>{{ t('diagnostics.adapter') }}</dt>
    <dd data-testid="adapter">{{ t(adapter) }}</dd>
    <dt>WebGL2</dt>
    <dd>{{ t(webgl2) }}</dd>
    <dt>{{ t('diagnostics.storage') }}</dt>
    <dd>{{ t(storage) }}</dd>
    <dt>{{ t('diagnostics.worker') }}</dt>
    <dd>{{ t(worker ? 'diagnostics.available' : 'diagnostics.unavailable') }}</dd>
    <dt>{{ t('diagnostics.isolated') }}</dt>
    <dd>{{ t(isolated ? 'diagnostics.enabled' : 'diagnostics.disabled') }}</dd>
    <dt>{{ t('diagnostics.gamepad') }}</dt>
    <dd>{{ t(gamepad) }}</dd>
    <dt>{{ t('diagnostics.transport') }}</dt>
    <dd data-testid="transport">{{ t(transport) }}</dd>
    <dt>{{ t('diagnostics.rtc') }}</dt>
    <dd data-testid="rtc">{{ t(rtc) }}</dd>
  </dl>
  <p class="network-note">{{ t('diagnostics.network') }}</p>
  <p class="network-note">{{ t('diagnostics.compatibility') }}</p>
</template>
<style scoped>
dl {
  display: grid;
  grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
  overflow-wrap: anywhere;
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
