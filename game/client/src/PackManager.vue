<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef } from 'vue'
import { t, type Message } from './i18n'
import GameDialog from './GameDialog.vue'
import { download } from './identity/file'
import {
  displayEntries,
  displayName,
  panelCount,
  tokenCount,
  library,
  libraryKey,
  manifest,
  section,
  size,
  updateLibrary,
  type Files,
  type Entry,
  type Section,
} from './ui/packs'
import { exportPack, githubPack, localPack } from './ui/packSource'

const props = defineProps<{ kind: Section }>()
const emit = defineEmits<{ change: []; select: [kind: Section] }>()
const entries = shallowRef<Entry[]>([])
const query = ref('')
const choice = ref<string>()
const problem = ref<Message['key']>()
const panel = ref<'github' | 'remove'>()
const address = ref('')
const picker = ref<HTMLInputElement>()
const busy = ref(false)
const life = new AbortController()
onBeforeUnmount(() => life.abort())
const packs = computed(() => displayEntries(entries.value, props.kind))
const base = __DEFAULT_PACK__
const baseName = computed(() => t('packs.defaultName', { name: base.name }))
const matchesBase = computed(
  () =>
    props.kind === 'textures' &&
    (baseName.value + ' default').toLowerCase().includes(query.value.trim().toLowerCase()),
)
const matches = computed(() => {
  const term = query.value.trim().toLowerCase()
  return packs.value.filter(({ files }) =>
    [displayName(files), manifest(files).name, manifest(files).id].some((value) =>
      value.toLowerCase().includes(term),
    ),
  )
})
const selected = computed(() => {
  if (props.kind === 'textures' && choice.value === '') return
  return matches.value.find((e) => manifest(e.files).id === choice.value) ?? matches.value[0]
})
const baseSelected = computed(() => props.kind === 'textures' && !selected.value)
const info = computed(() => selected.value && manifest(selected.value.files))
const bytes = computed(() => packs.value.reduce((n, e) => n + size(e.files), 0))
const isMod = computed(() => props.kind === 'mods')
function reload() {
  try {
    entries.value = library()
    problem.value = undefined
  } catch {
    problem.value = 'packs.storage'
  }
}
reload()
window.addEventListener(
  'storage',
  (event) => {
    if (event.key !== null && event.key !== libraryKey) return
    if (panel.value === 'remove') open()
    reload()
  },
  { signal: life.signal },
)
function open(value?: typeof panel.value) {
  panel.value = value
  problem.value = undefined
}
async function install(source: () => Promise<Files>) {
  if (busy.value) return
  busy.value = true
  problem.value = undefined
  try {
    let files: Files
    try {
      files = await source()
    } catch (error) {
      const invalid =
        error instanceof SyntaxError ||
        (error instanceof Error &&
          ['cv:uiInvalid', 'packageInvalid', 'packageSize'].includes(error.message))
      problem.value = panel.value && !invalid ? 'packs.network' : 'packs.invalid'
      return
    }
    const id = manifest(files).id
    entries.value = await updateLibrary((items) => {
      life.signal.throwIfAborted()
      if (items.some((item) => manifest(item.files).id === id)) throw new Error('duplicate')
      items.push({ files, worlds: [] })
    })
    query.value = ''
    choice.value = id
    open()
    const kind = section(files)
    if (kind !== props.kind) emit('select', kind)
  } catch (e) {
    problem.value =
      e instanceof Error && e.message === 'duplicate' ? 'packs.duplicate' : 'packs.storage'
  } finally {
    busy.value = false
  }
}
function choose() {
  const file = picker.value!.files?.[0]
  picker.value!.value = ''
  if (file) void install(() => localPack(file))
}
function github() {
  void install(() =>
    githubPack(address.value, AbortSignal.any([life.signal, AbortSignal.timeout(15000)])),
  )
}
async function remove() {
  const target = selected.value
  if (!target || busy.value) return
  busy.value = true
  try {
    entries.value = await updateLibrary((items) => {
      const index = items.findIndex((item) => manifest(item.files).id === manifest(target.files).id)
      if (index < 0 || JSON.stringify(items[index]) !== JSON.stringify(target)) throw new Error()
      items.splice(index, 1)
    })
    open()
    emit('change')
  } catch {
    problem.value = 'packs.storage'
  } finally {
    busy.value = false
  }
}
function save() {
  if (info.value && selected.value)
    download(info.value.id + '.cvpack', exportPack(selected.value.files))
}
</script>
<template>
  <div class="pack-manager" :aria-busy="busy">
    <div class="pack-list">
      <input
        type="search"
        v-model="query"
        :aria-label="t(isMod ? 'packs.findMods' : 'packs.findTextures')"
        :placeholder="t(isMod ? 'packs.findMods' : 'packs.findTextures')"
        @input="choice = undefined"
        @keydown.enter.prevent
      />
      <div class="pack-rows" role="group" :aria-label="t(`settings.${kind}`)">
        <button
          v-for="entry in matches"
          :key="manifest(entry.files).id"
          type="button"
          class="pack-row"
          :aria-pressed="entry === selected"
          @click="choice = manifest(entry.files).id"
        >
          <span>{{ displayName(entry.files) }}</span>
          <small>{{ manifest(entry.files).version }}</small>
        </button>
        <p v-if="!matchesBase && !matches.length">
          {{ t(packs.length ? 'packs.noMatch' : isMod ? 'packs.noMods' : 'packs.noTextures') }}
        </p>
        <button
          v-if="!isMod"
          class="pack-row"
          type="button"
          :aria-pressed="baseSelected"
          @click="choice = ''"
        >
          <span>{{ baseName }}</span>
          <small>{{ t('packs.builtin') }}</small>
        </button>
      </div>
    </div>
    <section class="pack-details" aria-live="polite">
      <template v-if="baseSelected">
        <h3>{{ baseName }}</h3>
        <p>{{ t('packs.baseInfo', { format: base.format }) }}</p>
        <p>
          {{ t('packs.baseMappings', { blocks: base.blocks, items: base.items, gui: base.gui }) }}
        </p>
      </template>
      <template v-else-if="info && selected">
        <h3>{{ displayName(selected.files) }}</h3>
        <p>{{ t('packs.metadata', { id: info.id, version: info.version }) }}</p>
        <p>
          {{
            t(isMod ? 'packs.panels' : 'packs.theme', {
              count: isMod ? panelCount(selected.files) : tokenCount(selected.files),
            })
          }}
        </p>
        <p v-if="info.license">{{ t('packs.license', { license: info.license }) }}</p>
        <button type="button" @click="save">
          {{ t(isMod ? 'packs.exportMod' : 'packs.exportTexture') }}
        </button>
      </template>
      <p v-else-if="!packs.length">{{ t('packs.formats') }}</p>
    </section>
    <div class="pack-controls">
      <input type="file" hidden accept=".cvpack" ref="picker" @change="choose" />
      <button type="button" :disabled="busy" @click="picker?.click()">
        {{ t('packs.local') }}
      </button>
      <button type="button" :disabled="busy" @click="open('github')">
        {{ t('packs.github') }}
      </button>
      <button type="button" :disabled="busy || !selected" @click="open('remove')">
        {{ t('menu.deleteShort') }}
      </button>
    </div>
    <div class="pack-stats" role="status">
      <span>{{
        t(isMod ? 'packs.modsTotal' : 'packs.texturesTotal', {
          count: packs.length + (isMod ? 0 : 1),
          bytes,
        })
      }}</span>
      <span v-if="baseSelected">{{ t('packs.always') }}</span>
      <span v-else-if="selected">{{ t('packs.worlds', { count: selected.worlds.length }) }}</span>
      <span role="alert" v-if="problem && !panel">{{ t(problem) }}</span>
    </div>
    <GameDialog
      v-if="panel"
      :title="t(panel === 'github' ? 'packs.github' : 'packs.remove')"
      :busy="busy"
      :confirm="panel === 'github' ? t('packs.install') : t('menu.confirmDelete')"
      :negative="panel === 'remove'"
      @close="open()"
      @confirm="panel === 'github' ? github() : remove()"
    >
      <template v-if="panel === 'github'">
        <label
          >{{ t('packs.source')
          }}<input
            type="url"
            v-model.trim="address"
            :disabled="busy"
            @keydown.enter.prevent="github"
        /></label>
        <p>{{ t('packs.formats') }}</p>
      </template>
      <p v-else-if="info && selected">
        {{
          t('packs.confirm', { name: displayName(selected.files), count: selected.worlds.length })
        }}
      </p>
      <p v-if="busy">{{ t('app.loading') }}</p>
      <p v-if="problem" role="alert">{{ t(problem) }}</p>
    </GameDialog>
  </div>
</template>
<style scoped>
.config .pack-manager {
  --gap: calc(6 * var(--unit));
  display: grid;
  flex: 1;
  width: 100%;
  box-sizing: border-box;
  min-height: calc(106 * var(--unit));
  grid-template-columns: minmax(calc(146 * var(--unit)), 22%) minmax(0, 1fr);
  grid-template-rows: minmax(0, 1fr) auto;
  padding: var(--gap);
  gap: var(--gap);
  text-align: left;
}
.pack-list,
.pack-details {
  min-width: 0;
  min-height: 0;
}
.pack-list {
  display: flex;
  flex-direction: column;
  gap: var(--gap);
}
.config .pack-manager input:is([type='search'], [type='url']) {
  width: 100%;
  height: var(--row);
  background: #070709;
  border: 2px solid #aaa;
  padding: 0 calc(4 * var(--unit));
  flex: none;
}
.pack-rows,
.pack-details {
  overflow: auto;
  background: #06061060;
  border: 2px solid #0008;
  box-shadow: 0 2px #ffffff38;
  overflow-wrap: anywhere;
  padding: calc(3 * var(--unit));
}
.pack-rows {
  flex: 1;
  scroll-padding: 6px;
}
.config .pack-rows button {
  display: flex;
  justify-content: space-between;
  align-items: center;
  gap: 8px;
  width: 100%;
  text-align: left;
  padding: calc(4 * var(--unit));
  background: none;
  border: 2px solid transparent;
  box-shadow: none;
  margin: 2px 0;
  overflow-wrap: anywhere;
}
.config .pack-rows button:is(:hover, :focus-visible, [aria-pressed='true']) {
  border-color: white;
  outline: none;
  background: #0009;
  color: #fff;
}
.config .pack-rows small {
  margin: 0;
  color: #ddd;
  font-size: 0.8em;
}
.pack-details {
  padding: calc(12 * var(--unit));
  text-align: center;
}
.pack-details p {
  font-size: 0.94em;
}
.pack-details button {
  width: var(--menu-width);
  margin-top: var(--gap);
}
.pack-controls {
  display: grid;
  grid-template-columns: 1fr 1.3fr 0.72fr;
  gap: calc(3 * var(--unit));
}
.config .pack-controls button {
  font-size: calc(7.4 * var(--unit));
  padding: 4px 2px;
}
.pack-stats {
  display: flex;
  flex-wrap: wrap;
  justify-content: center;
  align-content: center;
  column-gap: calc(12 * var(--unit));
  font-size: calc(8 * var(--unit));
  line-height: 1.5;
  text-align: center;
}
.pack-stats span[role='alert'] {
  width: 100%;
}
.pack-manager .game-dialog label {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
}
@container (max-width: 650px) {
  .config .pack-manager {
    grid-template-columns: 38% minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) auto auto;
  }
  .pack-stats,
  .pack-controls {
    grid-column: 1/-1;
  }
  .config .pack-rows button {
    display: block;
  }
  .pack-details {
    padding: var(--gap);
  }
}
</style>
