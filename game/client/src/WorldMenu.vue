<script setup lang="ts">
import { onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { failure, type Message, t } from './i18n'
import WorldImport from './WorldImport.vue'
const importing = ref(false)
import WorldTools from './WorldTools.vue'
const selected = shallowRef<World>()
import CreateWorld from './CreateWorld.vue'
import { pick, attach, listWorlds, type World } from './worlds'

defineEmits<{ enter: [world: World] }>()
defineProps<{ ready: boolean }>()
const worlds = shallowRef<World[]>([])
const blocked = shallowRef(new Set<string>())
const problem = ref<Message>()
async function connect() {
  problem.value = undefined
  try {
    await attach()
    await list()
  } catch (e) {
    if (!(e instanceof DOMException && e.name === 'AbortError')) problem.value = failure(e)
  }
}
const skipped = ref(0)
const creating = ref(false)
function close(created: boolean) {
  importing.value = false
  selected.value = undefined
  creating.value = false
  if (created) void list()
}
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
    const result = await listWorlds()
    worlds.value = result.list
    blocked.value = result.blocked
    skipped.value = result.skipped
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
  <CreateWorld v-if="creating" @close="close" />
  <WorldImport v-else-if="importing" @close="close" /><WorldTools
    v-else-if="selected"
    :world="selected"
    @close="close(true)"
  />
  <div v-else class="shelf" aria-live="polite">
    <h2>{{ t('menu.worlds') }}</h2>
    <template v-if="listing === 'failed'">
      <p>{{ t('menu.readError') }}</p>
      <button @click="list">{{ t('menu.refresh') }}</button>
    </template>
    <p v-else-if="listing === 'loading'">{{ t('app.loading') }}</p>
    <p v-else-if="!worlds.length">{{ t('menu.empty') }}</p>
    <ul v-else>
      <li v-for="world in worlds" :key="world.id">
        <button class="quiet" @click="selected = world">{{ t('menu.manage') }}</button>
        <button
          class="quiet"
          :disabled="!!world.folder || !ready || gpu !== 'available'"
          @click="$emit('enter', world)"
        >
          {{ t('menu.enter') }}
        </button>

        <small v-if="world.folder">{{ t('menu.readonly') }}</small>
        <small v-if="blocked.has(world.id)">{{ t('errors.permission') }}</small
        ><strong>{{ world.name }}</strong
        ><small>{{ t('menu.summary', { mode: t(`menu.${world.mode}`), seed: world.seed }) }}</small>
      </li>
    </ul>
    <p v-if="listing === 'loaded' && skipped" role="alert">
      {{ t('menu.skipped', { count: skipped }) }}
    </p>
    <button v-if="listing === 'loaded'" @click="creating = true">{{ t('menu.new') }}</button>
    <button v-if="listing === 'loaded'" class="quiet" @click="importing = true">
      {{ t('menu.import') }}
    </button>
    <button class="quiet" v-if="pick && listing === 'loaded'" @click="connect">
      {{ t('menu.attach') }}
    </button>
    <small class="storage-warning">{{ t('menu.backupWarning') }}</small>
    <p role="alert" v-if="problem">{{ t(problem) }}</p>
    <template v-if="ready && gpu === 'missing'">
      <p>{{ t('gpu.help') }}</p>
      <div class="actions">
        <button class="quiet" @click="check">{{ t('menu.check') }}</button>
        <a href="#/terrain">{{ t('terrain.title') }} →</a>
      </div>
    </template>
    <p v-else-if="gpu === 'checking'">{{ t('diagnostics.checking') }}</p>
    <slot v-if="ready && listing === 'loaded' && gpu === 'available' && !problem" />
  </div>
</template>
<style>
.shelf .storage-warning {
  margin-top: 18px;
  line-height: 1.5;
}
.shelf li button {
  float: right;
  margin-left: 10px;
}
.shelf li {
  display: flow-root;
  padding: 12px 0;
  border-top: 1px solid #ffffff30;
}
.shelf small {
  display: block;
  color: #c2cedc;
  margin-top: 5px;
}
fieldset {
  border: none;
  margin: 0;
  padding: 0;
  min-width: 0;
}
.shelf label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  margin: 14px 0;
}
.shelf input,
.shelf select {
  font: inherit;
  background: #0b1b2c;
  color: inherit;
  min-width: 0;
  padding: 8px;
  border: 1px solid #62788a;
  accent-color: #ffda87;
}
.shelf input:not([type='checkbox']),
.shelf select {
  width: 57%;
  box-sizing: border-box;
}
.shelf .actions {
  margin-top: 16px;
}

.shelf {
  background: #102336ed;
  padding: 24px;
  box-shadow: 0 5px #081829;
  border-top: 3px solid #ffda87;
}
.shelf h2 {
  font-size: 20px;
  margin: 0;
}
.shelf p {
  color: #d5dfed;
  line-height: 1.55;
  margin: 12px 0;
}
.shelf ul {
  list-style: none;
  padding: 0;
  max-height: 30vh;
  overflow: auto;
  overflow-wrap: anywhere;
}
</style>
