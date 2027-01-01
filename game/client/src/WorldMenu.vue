<script setup lang="ts">
import GameDialog from './GameDialog.vue'
import { computed, nextTick, onMounted, onUnmounted, ref, shallowRef, watchEffect } from 'vue'
import { failure, type Message, t } from './i18n'
import SkinPreview from './identity/SkinPreview.vue'
import type { Profile } from './identity/art'
import LastCharacter from './identity/LastCharacter.vue'
import type { Character } from './identity/visits'
import WorldImport from './WorldImport.vue'
import WorldTools from './WorldTools.vue'
import CreateWorld from './CreateWorld.vue'
import { listWorlds, removeWorld, type World } from './worlds'

const emit = defineEmits<{ enter: [world: World]; close: [] }>()
const props = defineProps<{
  ready: boolean
  characters: Character[]
  active: Character & { profile: Profile }
}>()
const importing = ref(false)
const selected = shallowRef<World>()
const worlds = shallowRef<World[]>([])
const problem = ref<Message>()
const busy = ref(false)
const skipped = ref(0)
const creating = ref(false)
const editing = ref<number>()
const query = ref('')
const choice = ref<string>()
const matches = computed(() =>
  worlds.value.filter((w) => w.name.toLowerCase().includes(query.value.trim().toLowerCase())),
)
const listing = ref<'loading' | 'loaded' | 'failed'>('loading')
const current = computed(() =>
  listing.value === 'loaded' && !busy.value
    ? matches.value.find((w) => w.id === choice.value)
    : undefined,
)
const target = shallowRef<World>()
const page = ref<HTMLElement>()
let revisions = new Map<string, number>()
async function remove() {
  const world = target.value
  if (!world || busy.value) return
  busy.value = true
  problem.value = undefined
  try {
    const result = await removeWorld(world, revisions.get(world.id))
    if (result === 'incomplete') problem.value = { key: 'menu.cleanup' }
    choice.value = undefined
    query.value = ''
    await list()
  } catch (e) {
    problem.value = failure(e)
  } finally {
    target.value = undefined
    await nextTick()
    busy.value = false
    page.value?.focus()
  }
}
function enter(world = current.value) {
  if (world && props.ready && gpu.value === 'available' && !busy.value) emit('enter', world)
}
async function close(id?: string) {
  problem.value = undefined
  importing.value = creating.value = false
  editing.value = undefined
  const refresh = !!selected.value || !!id
  selected.value = undefined
  if (id) {
    query.value = ''
    choice.value = id
  }
  if (refresh) await list()
  await nextTick()
  page.value?.focus()
}
const gpu = ref<'checking' | 'available' | 'missing'>('checking')
// A keyboard or controller can submit before the adapter check finishes.
// Keep the form mounted and locked until the new world can open.
const pending = shallowRef<World>()
watchEffect(() => {
  const world = pending.value
  if (!world) return
  if (gpu.value === 'missing') void close(world.id)
  else if (props.ready && gpu.value === 'available') enter(world)
  else return
  pending.value = undefined
})
let attempt = 0
let timer = 0
async function check() {
  const id = ++attempt
  gpu.value = 'checking'
  clearTimeout(timer)
  timer = window.setTimeout(() => {
    // Offer a retry, but still accept a slow adapter until a newer check starts.
    gpu.value = 'missing'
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
    revisions = result.revisions
    worlds.value = result.list
    skipped.value = result.skipped
    listing.value = 'loaded'
  } catch {
    listing.value = 'failed'
  }
}
onMounted(() => {
  page.value?.focus()
  void check()
  void list()
})
onUnmounted(() => {
  attempt++
  clearTimeout(timer)
})
</script>
<template>
  <CreateWorld
    v-if="creating || editing !== undefined"
    :original="selected"
    :revision="editing"
    :worlds="worlds"
    :checking="!ready || gpu === 'checking'"
    :missing="gpu === 'missing'"
    @created="pending = $event"
    @close="close"
  />
  <WorldImport v-else-if="importing" @close="close" />
  <div v-else class="shelf browser-menu" ref="page" tabindex="-1" @keydown.esc="emit('close')">
    <div class="world-heading">
      <h2>{{ t('menu.choose') }}</h2>
      <input
        type="search"
        :aria-label="t('menu.search')"
        :placeholder="t('menu.search')"
        v-model="query"
        @input="choice = undefined"
      />
      <div class="current-character" :aria-label="t('identity.current')" role="group">
        <SkinPreview :profile="active.profile" />
        <span :title="active.name">{{ active.name }}</span>
      </div>
    </div>
    <div class="entries" aria-live="polite">
      <template v-if="listing === 'failed'">
        <p>{{ t('menu.readError') }}</p>
        <button @click="list">{{ t('menu.refresh') }}</button>
      </template>
      <p v-else-if="listing === 'loading'">{{ t('app.loading') }}</p>
      <p v-else-if="!matches.length">{{ t(worlds.length ? 'menu.noResults' : 'menu.empty') }}</p>
      <ul v-else :aria-label="t('menu.worlds')">
        <li v-for="world in matches" :key="world.id">
          <button
            class="world-row quiet"
            :aria-pressed="choice === world.id"
            @click="choice = world.id"
            @dblclick="enter(world)"
            @keydown.enter.prevent="enter(world)"
          >
            <i aria-hidden="true"></i>
            <span>
              <span>{{ world.name }}</span>
              <small>{{
                t('menu.summary', { mode: t(`menu.${world.mode}`), seed: world.seed })
              }}</small>
              <LastCharacter
                :destination="{ world: world.id }"
                :characters="characters"
                :active="active"
              />
            </span>
          </button>
        </li>
      </ul>
      <p v-if="listing === 'loaded' && skipped" role="alert">
        {{ t('menu.skipped', { count: skipped }) }}
      </p>
      <p v-if="problem" role="alert">{{ t(problem) }}</p>
      <template v-if="ready && gpu === 'missing'">
        <p>{{ t('gpu.help') }}</p>
        <button class="quiet" @click="check">{{ t('menu.check') }}</button>
      </template>
      <p v-else-if="gpu === 'checking'">{{ t('diagnostics.checking') }}</p>
    </div>
    <small class="storage-warning">{{ t('menu.backupWarning') }}</small>
    <div class="menu-buttons">
      <div>
        <button :disabled="!current || !ready || gpu !== 'available'" @click="enter()">
          {{ t('menu.enter') }}
        </button>
        <button :disabled="busy || listing !== 'loaded'" @click="creating = true">
          {{ t('menu.new') }}
        </button>
      </div>
      <div>
        <button class="quiet" :disabled="!current" @click="selected = current">
          {{ t('menu.manage') }}
        </button>
        <button class="quiet" :disabled="!current" @click="target = current">
          {{ t('menu.delete') }}
        </button>
        <button class="quiet" :disabled="busy || listing !== 'loaded'" @click="importing = true">
          {{ t('menu.import') }}
        </button>
        <button class="quiet" data-back @click="emit('close')">{{ t('app.back') }}</button>
      </div>
    </div>
    <WorldTools v-if="selected" :world="selected" @close="close()" @configure="editing = $event" />
    <GameDialog
      v-if="target"
      :title="t('menu.delete')"
      :message="t('menu.deleteNote', { name: target.name })"
      negative
      :confirm="t('menu.confirmDelete')"
      :busy="busy"
      @close="target = undefined"
      @confirm="remove"
    />
  </div>
</template>
<style>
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
  background:
    var(--pack-menu, none) 0 0/32px 32px,
    #1c1a20da;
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
.shelf.browser-menu {
  display: flex;
  flex-direction: column;
  align-items: center;
  height: calc(100dvh / var(--menu-scale));
  min-height: 360px;
  outline: none;
}
.shelf.browser-menu h2,
.shelf.config h2 {
  margin: calc(6 * var(--unit)) 0;
  font-size: calc(9 * var(--unit));
  font-weight: 400;
}
.world-heading {
  width: 100%;
  display: grid;
  grid-template-columns: 1fr min(58%, calc(200 * var(--unit))) 1fr;
  align-items: center;
}
.world-heading :is(h2, input) {
  grid-column: 2;
}
.world-heading .current-character {
  grid-column: 3;
  grid-row: 1 / 3;
  justify-self: end;
  display: flex;
  align-items: center;
  min-width: 0;
  max-width: 94%;
  padding-right: 4%;
  font-size: calc(8 * var(--unit));
}
.current-character span {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.world-heading .skin-preview {
  width: calc(27 * var(--unit));
  height: calc(44 * var(--unit));
  --zoom: tan(atan2(var(--unit), 3.6px));
  flex: none;
}
@media (max-width: 620px) {
  .world-heading .current-character {
    flex-direction: column;
    font-size: 13px;
  }
  .world-heading .skin-preview {
    height: 60px;
    --zoom: 0.39;
  }
}
.shelf.browser-menu input[type='search'] {
  width: 100%;
  height: calc(20 * var(--unit));
  margin-bottom: calc(6 * var(--unit));
  border: 2px solid #aaa;
  background: black;
  image-rendering: pixelated;
  border-image: var(--pack-text, none) 1 fill / 2px;
}
.shelf.browser-menu input[type='search']:focus {
  outline: none;
  border-color: white;
  border-image-source: var(--pack-textFocus, none);
}
.entries {
  width: 100%;
  flex: 1;
  overflow: auto;
  display: flex;
  align-items: center;
  flex-direction: column;
  padding: 10px 0;
  background:
    var(--pack-header, linear-gradient(#fff4, #0008)) top/64px 4px repeat-x,
    var(--pack-footer, linear-gradient(#0008, #fff4)) bottom/64px 4px repeat-x,
    var(--pack-list, none) 0 0/32px 32px,
    #0005;
}
.entries > * {
  flex: none;
  width: min(94%, calc(308 * var(--unit)));
}
.browser-menu .storage-warning {
  width: 100%;
  box-sizing: border-box;
  margin: 0;
  color: #ffe297;
  font-size: calc(7.5 * var(--unit));
  padding: calc(4 * var(--unit));
  text-wrap: balance;
  background: #080911a6;
  line-height: 1.4;
}
.entries ul {
  max-height: none;
  margin: 0;
  overflow: visible;
}
.entries li {
  padding: 0;
  border: none;
}
.shelf .entries .world-row {
  display: flex;
  align-items: center;
  line-height: 1.25;
  gap: calc(4 * var(--unit));
  text-align: left;
  margin: 0;
  width: 100%;
  background: none;
  border: 2px solid transparent;
  box-shadow: none;
  overflow-wrap: anywhere;
}
.entries .world-row[aria-pressed='true'],
.entries .world-row:hover,
.entries .world-row:focus-visible {
  background: #0008;
  border-color: white;
  outline: none;
}
.world-row i {
  flex: none;
  width: calc(3.5em + 4px);
  aspect-ratio: 1;
  background: var(--pack-unknown, url('./mill.png')) center/cover;
}
.world-row:hover i {
  background-image: var(--pack-join, none), var(--pack-unknown, url('./mill.png'));
}
.world-row small {
  color: #bbbbbb;
  font-size: 0.9em;
  margin-top: 2px;
}
.menu-buttons {
  width: min(96%, calc(320 * var(--unit)));
  padding: calc(6 * var(--unit)) 0;
}
.menu-buttons div {
  display: flex;
  gap: calc(4 * var(--unit));
}
.menu-buttons div + div {
  margin-top: calc(4 * var(--unit));
}
.menu-buttons button {
  flex: 1;
  overflow-wrap: anywhere;
}
@media (max-width: 560px) {
  .menu-buttons div {
    flex-wrap: wrap;
  }
  .menu-buttons button {
    flex-basis: 28%;
  }
}
</style>
