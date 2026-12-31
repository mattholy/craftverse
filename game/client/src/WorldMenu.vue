<script setup lang="ts">
import { onMounted, onUnmounted, ref, shallowRef } from 'vue'
import { failure, type Message, t } from './i18n'
import TitleMark from './TitleMark.vue'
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
function close(created: boolean, warning?: Message['key']) {
  problem.value = warning ? { key: warning } : undefined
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
    @close="close(true, $event)"
  />
  <div v-else class="shelf home" aria-live="polite">
    <TitleMark />
    <h2>{{ t('menu.local') }}</h2>
    <template v-if="listing === 'failed'">
      <p>{{ t('menu.readError') }}</p>
      <button @click="list">{{ t('menu.refresh') }}</button>
    </template>
    <p v-else-if="listing === 'loading'">{{ t('app.loading') }}</p>
    <p v-else-if="!worlds.length">{{ t('menu.empty') }}</p>
    <ul v-else :aria-label="t('menu.worlds')">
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
    <div class="start-actions">
      <button v-if="listing === 'loaded'" @click="creating = true">{{ t('menu.new') }}</button>
      <button v-if="listing === 'loaded'" class="quiet" @click="importing = true">
        {{ t('menu.import') }}
      </button>
      <button class="quiet" v-if="pick && listing === 'loaded'" @click="connect">
        {{ t('menu.attach') }}
      </button>
    </div>
    <div class="options"><slot name="options" /></div>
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
  background: #17161d;
  color: inherit;
  min-width: 0;
  padding: 8px;
  border: 1px solid #a7a3a5;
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
  background: #1c1a20da;
  padding: 24px;
  box-shadow: 0 5px #081829;
  border: 2px solid #121018;
}
.shelf h2 {
  text-align: center;
  font-size: 24px;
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
.shelf.home {
  background: none;
  box-shadow: none;
  border: none;
  padding: 0;
  display: flex;
  flex-direction: column;
  align-items: center;
}
.home > *:not(h1) {
  width: min(92%, 420px);
  text-align: center;
}
.home h2 {
  display: flex;
  align-items: center;
  gap: 16px;
  justify-content: center;
  font-size: 21px;
  letter-spacing: 0.12em;
}
.home h2::before,
.home h2::after {
  content: '';
  flex: 1;
  height: 3px;
  background: #fff4cd;
  box-shadow: 0 2px #1a172a99;
}
.home p,
.home .storage-warning {
  color: white;
  text-shadow:
    1px 2px 1px #000,
    0 0 4px #000,
    0 0 12px #000;
}
.home .storage-warning {
  margin-top: 22px;
  text-wrap: balance;
  line-height: 1.6;
  font-weight: 600;
}
.home .start-actions,
.home .options {
  display: grid;
  gap: 9px;
}
.home .options {
  grid-template-columns: repeat(2, minmax(0, 1fr));
  margin-top: 20px;
}
.options button {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}
.start-actions button,
.options button {
  font-size: 18px;
  min-height: 48px;
}
.home ul {
  max-height: 22vh;
  background: #10111dd9;
  border: 2px solid #0f101a;
  scroll-padding: 6px;
}
.home li {
  text-align: left;
  padding: 12px;
}
.home li button {
  padding: 9px 12px;
}
.home li:hover {
  background: #fff2;
}
.home .actions {
  justify-content: center;
}
@media (max-height: 720px) {
  main > section:has(.home) {
    padding-top: 4vh;
  }
  .home .storage-warning {
    margin-top: 12px;
  }
}
</style>
