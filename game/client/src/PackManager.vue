<script setup lang="ts">
import { computed, onBeforeUnmount, ref, shallowRef } from 'vue'
import PackDescription from '../../../shared/cvpack/PackDescription.vue'
import { compareVersions, updateUrl } from '../../../shared/cvpack/manifest'
import builtinIcon from '../../builtin/trail/icon.png?inline'
import { i18n, t, type Message } from './i18n'
import GameDialog from './GameDialog.vue'
import { download } from './identity/file'
import {
  displayEntries,
  info as metadata,
  packKey,
  hasSection,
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
  return matches.value.find((e) => packKey(e.files) === choice.value) ?? matches.value[0]
})
const baseSelected = computed(() => props.kind === 'textures' && !selected.value)
const info = computed(() => selected.value && manifest(selected.value.files))
const details = computed(() => selected.value && metadata(selected.value.files))
const related = computed(() => entries.value.filter((e) => manifest(e.files).id === info.value?.id))
const worldCount = computed(
  () => new Set(related.value.flatMap((e) => [...e.worlds, ...(e.textures ?? [])])).size,
)
const updates = shallowRef(new Map<string, Files>())
function summary(files: Files) {
  const locale = i18n.global.locale.value
  const text = files[locale === 'en-US' ? 'localization/en-US.json' : 'localization/zh-CN.json']
  return text?.short_desc ?? metadata(files)?.short_desc ?? text?.intro ?? ''
}
const checking = ref(false)
async function check(files: Files, automatic = false) {
  const url = updateUrl(metadata(files)?.repo)
  if (!url || life.signal.aborted) return
  const visible = () => !automatic && selected.value?.files === files
  if (!automatic) {
    checking.value = true
    problem.value = undefined
  }
  try {
    const next = await githubPack(url, AbortSignal.any([life.signal, AbortSignal.timeout(15000)]))
    if (life.signal.aborted || !entries.value.some((item) => item.files === files)) return
    if (manifest(next).id !== manifest(files).id || metadata(next)?.repo !== metadata(files)?.repo)
      throw new Error()
    if (
      compareVersions(manifest(next).version, manifest(files).version) > 0 &&
      !entries.value.some((e) => packKey(e.files) === packKey(next))
    )
      updates.value = new Map(updates.value).set(packKey(files), next)
    else if (visible()) problem.value = 'packs.current'
  } catch {
    if (visible()) problem.value = 'packs.network'
  } finally {
    if (!automatic) checking.value = false
  }
}
async function setAutoCheck(event: Event) {
  const entry = selected.value
  const repo = details.value?.repo
  const checkbox = event.target as HTMLInputElement
  const enabled = checkbox.checked
  if (!entry || !repo || busy.value) return
  busy.value = true
  try {
    const key = packKey(entry.files)
    entries.value = await updateLibrary((items) => {
      const item = items.find((e) => packKey(e.files) === key)
      if (!item || metadata(item.files)?.repo !== repo) throw new Error()
      if (enabled) item.checkedRepo = repo
      else delete item.checkedRepo
    })
    const files = entries.value.find((e) => packKey(e.files) === key)?.files
    if (enabled && files) void check(files, true)
  } catch {
    checkbox.checked = !enabled
    problem.value = 'packs.storage'
  } finally {
    busy.value = false
  }
}
async function checkOnOpen() {
  // A package cannot opt itself in. Fetch serially, only from the exact
  // repository the player chose, and leave every world's version unchanged.
  for (const { checkedRepo, files } of packs.value) {
    if (life.signal.aborted) return
    if (checkedRepo && checkedRepo === metadata(files)?.repo) await check(files, true)
  }
}
const update = computed(() => selected.value && updates.value.get(packKey(selected.value.files)))
function applyUpdate() {
  const next = update.value
  if (next) void install(async () => next)
}
function dropped(event: DragEvent) {
  if (panel.value || busy.value) return
  const list = event.dataTransfer?.files
  if (list?.length === 1) void install(() => localPack(list[0]!))
  else problem.value = 'packs.invalid'
}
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
void checkOnOpen()
window.addEventListener(
  'storage',
  (event) => {
    if (event.key !== null && event.key !== libraryKey) return
    updates.value = new Map()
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
    const id = packKey(files)
    entries.value = await updateLibrary((items) => {
      life.signal.throwIfAborted()
      if (items.some((item) => packKey(item.files) === id)) throw new Error('duplicate')
      items.push({ files, worlds: [] })
    })
    query.value = ''
    updates.value = new Map()
    choice.value = id
    open()
    const kind = section(files)
    if (!hasSection(files, props.kind)) emit('select', kind)
  } catch (e) {
    problem.value =
      e instanceof Error && e.message === 'duplicate' ? 'packs.duplicate' : 'packs.storage'
  } finally {
    busy.value = false
  }
}
function selectPack(files: Files) {
  choice.value = packKey(files)
  problem.value = undefined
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
      const id = manifest(target.files).id
      const group = items.filter((item) => manifest(item.files).id === id)
      if (!group.length || JSON.stringify(group) !== JSON.stringify(related.value))
        throw new Error()
      // Declarative packages own only these bindings and per-world UI options.
      // Remove all versions and both views in the same storage transaction.
      items.splice(0, items.length, ...items.filter((item) => manifest(item.files).id !== id))
    })
    updates.value = new Map()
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
  <div class="pack-manager" :aria-busy="busy" @dragover.prevent @drop.prevent="dropped">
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
          :key="packKey(entry.files)"
          type="button"
          class="pack-row"
          :aria-pressed="entry === selected"
          @click="selectPack(entry.files)"
          :title="summary(entry.files)"
        >
          <span class="pack-icon">
            <img alt="" :src="metadata(entry.files)?.icon ?? builtinIcon" />
            <span
              v-if="updates.has(packKey(entry.files))"
              class="badge"
              role="img"
              :aria-label="t('packs.update')"
            />
          </span>
          <span class="pack-copy">
            <strong>{{ displayName(entry.files) }}</strong>
            <small
              ><span>{{ metadata(entry.files)?.author }}</span
              ><span>{{ manifest(entry.files).version }}</span></small
            >
            <small class="summary">{{ summary(entry.files) }}</small>
          </span>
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
    <div class="pack-main">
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
          <p v-if="details?.permissions.length">
            {{ t('packs.permissions', { ids: details.permissions.join(', ') }) }}
          </p>
          <label v-if="details?.repo" class="auto-check">
            <input
              type="checkbox"
              :checked="selected.checkedRepo === details.repo"
              :disabled="busy"
              @change="setAutoCheck"
            />
            {{ t('packs.autoCheck', { repo: details.repo }) }}
          </label>
          <PackDescription v-if="details?.description" :text="details.description" />
          <p v-else>{{ summary(selected.files) }}</p>
        </template>
        <p v-else-if="!packs.length">{{ t('packs.formats') }}</p>
      </section>
      <div class="pack-footer">
        <button v-if="update" type="button" :disabled="busy" @click="applyUpdate">
          {{ t('packs.update') }} · {{ manifest(update).version }}
        </button>
        <button
          v-else-if="details?.repo"
          type="button"
          :title="details.repo"
          :disabled="busy || checking"
          @click="selected && check(selected.files)"
        >
          {{ t(checking ? 'app.loading' : 'packs.check') }}
        </button>
        <button v-if="selected" type="button" :disabled="busy" @click="save">
          {{ t(isMod ? 'packs.exportMod' : 'packs.exportTexture') }}
        </button>
        <button type="button" :disabled="busy || !selected" @click="open('remove')">
          {{ t('menu.deleteShort') }}
        </button>
      </div>
    </div>
    <div class="pack-controls">
      <input type="file" hidden accept=".cvpack" ref="picker" @change="choose" />
      <button type="button" :disabled="busy" @click="picker?.click()">
        {{ t('packs.local') }}
      </button>
      <button type="button" :disabled="busy" @click="open('github')">
        {{ t('packs.github') }}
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
      <span v-else-if="selected">{{ t('packs.worlds', { count: worldCount }) }}</span>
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
        {{ t('packs.confirm', { name: displayName(selected.files), count: worldCount }) }}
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
  grid-template-columns: 1fr 1.3fr;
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

  .pack-details {
    padding: var(--gap);
  }
}
.pack-main {
  display: flex;
  min-height: 0;
  min-width: 0;
  flex-direction: column;
  gap: var(--gap);
}
.pack-details {
  flex: 1;
}
.pack-details .auto-check {
  display: inline-flex;
  align-items: center;
  gap: 0.5em;
  font-size: 0.82em;
  max-width: 100%;
}
.pack-footer {
  display: flex;
  justify-content: flex-end;
  gap: var(--gap);
  flex-wrap: wrap;
}
.config .pack-footer button {
  width: auto;
  min-width: calc(44 * var(--unit));
  padding-inline: calc(6 * var(--unit));
}
.pack-icon {
  position: relative;
  width: 24%;
  flex: none;
}
.pack-icon img {
  width: 100%;
  aspect-ratio: 1;
  object-fit: contain;
  image-rendering: pixelated;
  display: block;
}
.badge {
  position: absolute;
  right: 0;
  top: 0;
  width: 0.65em;
  height: 0.65em;
  border-radius: 50%;
  background: #ff423e;
  box-shadow: 0 0 0 2px #201620;
  animation: pulse 1.3s ease-in-out infinite alternate;
}
@keyframes pulse {
  to {
    transform: scale(1.25);
  }
}
@media (prefers-reduced-motion: reduce) {
  .badge {
    animation: none;
  }
}
.pack-copy {
  flex: 1;
  min-width: 0;
  display: grid;
  gap: calc(1.2 * var(--unit));
}
.pack-copy > small {
  display: flex;
  justify-content: space-between;
  gap: 0.4em;
}
.pack-copy > strong {
  font-weight: normal;
}
.pack-copy > .summary {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  white-space: normal;
  line-height: 1.3;
}
.pack-copy strong,
.pack-copy small span {
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
</style>
