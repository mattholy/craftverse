<script setup lang="ts">
import { onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { t } from './i18n'
import { catalog } from './catalog'

defineProps<{ ready: boolean }>()
const worlds = shallowRef<{ id: string; name: string }[]>([])
const listing = ref<'loading' | 'loaded' | 'failed'>('loading')
const gpu = ref<'checking' | 'available' | 'missing'>('checking')
let attempt = 0
let timer = 0
async function check() {
  const id = ++attempt
  gpu.value = 'checking'
  clearTimeout(timer)
  timer = window.setTimeout(() => {
    gpu.value = 'missing'
    attempt++
  }, 10000)
  try {
    const api = navigator as Navigator & { gpu?: { requestAdapter(): Promise<unknown> } }
    const adapter = await api.gpu?.requestAdapter()
    if (id === attempt) gpu.value = adapter ? 'available' : 'missing'
  } catch {
    if (id === attempt) gpu.value = 'missing'
  } finally {
    if (id === attempt) clearTimeout(timer)
  }
}
async function list() {
  listing.value = 'loading'
  try {
    worlds.value = await catalog('worlds', 'readonly', (store) => store.getAll())
    listing.value = 'loaded'
  } catch {
    listing.value = 'failed'
  }
}
onMounted(() => {
  void check()
  void list()
})
onUnmounted(() => {
  attempt++
  clearTimeout(timer)
})
</script>
<template>
  <div class="shelf" aria-live="polite">
    <h2>{{ t('menu.worlds') }}</h2>
    <template v-if="listing === 'failed'">
      <p>{{ t('menu.readError') }}</p>
      <button @click="list">{{ t('menu.refresh') }}</button>
    </template>
    <p v-else-if="listing === 'loading'">{{ t('app.loading') }}</p>
    <p v-else-if="!worlds.length">{{ t('menu.empty') }}</p>
    <ul v-else>
      <li v-for="world in worlds" :key="world.id">{{ world.name }}</li>
    </ul>
    <template v-if="ready && gpu === 'missing'">
      <p>{{ t('gpu.help') }}</p>
      <div class="actions">
        <button class="quiet" @click="check">{{ t('menu.check') }}</button>
        <a href="#/terrain">{{ t('terrain.title') }} →</a>
      </div>
    </template>
    <p v-else-if="gpu === 'checking'">{{ t('diagnostics.checking') }}</p>
  </div>
</template>
<style scoped>
.shelf {
  background: #102336ed;
  padding: 24px;
  box-shadow: 0 5px #081829;
  border-top: 3px solid #ffda87;
}
h2 {
  font-size: 20px;
  margin: 0;
}
p {
  color: #d5dfed;
  line-height: 1.55;
  margin: 12px 0;
}
ul {
  list-style: none;
  padding: 0;
  max-height: 30vh;
  overflow: auto;
  overflow-wrap: anywhere;
}
</style>
