<script setup lang="ts">
import { computed, onMounted, ref } from 'vue'
import { failure, i18n, t, type Message } from './i18n'
import { availableName, worldSeed } from './world-input'
import { configureWorld, create, type World } from './worlds'
import {
  choosePack,
  chooseVersion,
  moveResource,
  packChoices,
  type PackChoice,
  type PackDraft,
} from './worldEditor'
import {
  displayName,
  enabled,
  fields,
  fieldSection,
  library,
  packKey,
  values,
  type Entry,
  type Section,
} from './ui/packs'
import WorldChoices from './WorldChoices.vue'

const props = defineProps<{
  worlds: World[]
  checking: boolean
  missing: boolean
  original?: World
  revision?: number
}>()
const emit = defineEmits<{ close: [id?: string]; created: [world: World] }>()
const form = ref<HTMLFormElement>()
const id = props.original?.id ?? crypto.randomUUID()
const name = ref(props.original?.name ?? t('menu.default'))
const seed = ref(props.original?.seed ?? '')
const mode = ref<World['mode']>(props.original?.mode ?? 'creative')
const night = ref(false)
const busy = ref(false)
const error = ref<Message>()
const title = computed(() => name.value.trim())
const preview = computed(() =>
  availableName(
    title.value,
    props.worlds.filter((w) => w.id !== id),
  ),
)
const resolvedSeed = computed(() => props.original?.seed ?? worldSeed(seed.value))

// Only this draft is mutable until the world and its choices can be published together.
const draft = ref<PackDraft>()
const groups = ref<PackChoice[]>([])
try {
  const entries = library()
  groups.value = packChoices(entries, id)
  draft.value = { entries, initial: JSON.stringify(entries) }
} catch {
  // Still allow world creation if the local UI library is unavailable.
}
// Preserve mod registration order when the selected revision changes.
const choices = computed(() => {
  const byEntry = new Map(groups.value.map((choice) => [choice.selected, choice]))
  return (draft.value?.entries ?? []).flatMap((entry) => byEntry.get(entry) ?? [])
})
const tab = ref('base')
const pages = computed(() =>
  choices.value.flatMap(({ selected: entry }) => {
    if (!enabled(entry, 'mods', id) && !enabled(entry, 'textures', id)) return []
    const options = fields(entry.files).filter((field) => enabled(entry, fieldSection(field), id))
    return options.length ? [{ key: packKey(entry.files), entry, options }] : []
  }),
)
const tabs = computed(() => [
  { key: 'base', title: t('worldEditor.basic') },
  { key: 'mods', title: t('worldEditor.mods') },
  { key: 'textures', title: t('worldEditor.resources') },
  ...pages.value.map((p) => ({ key: p.key, title: displayName(p.entry.files) })),
])
const selected = computed(() => pages.value.find((p) => p.key === tab.value))

function toggle(entry: Entry, kind: Section, value: boolean) {
  choosePack(draft.value!.entries, id, entry, kind, value)
  error.value = undefined
}
function move(entry: Entry, delta: -1 | 1) {
  moveResource(draft.value!.entries, id, entry, delta)
  error.value = undefined
}
function switchVersion(choice: PackChoice, version: string) {
  chooseVersion(draft.value!.entries, id, choice, version)
  error.value = undefined
}
function adjust(entry: Entry, key: string, event: Event) {
  const input = event.target as HTMLInputElement
  // Store explicit choices only. A mixed pack can have a disabled section.
  entry.settings ??= {}
  entry.settings[id] ??= {}
  entry.settings[id][key] = input.type === 'checkbox' ? input.checked : input.valueAsNumber
}
function moveTab(event: KeyboardEvent) {
  const all = tabs.value
  const current = all.findIndex((item) => item.key === tab.value)
  const next =
    event.key === 'Home'
      ? 0
      : event.key === 'End'
        ? all.length - 1
        : (current + (event.key === 'ArrowLeft' ? -1 : 1) + all.length) % all.length
  tab.value = all[next]!.key
  form.value?.querySelectorAll<HTMLButtonElement>('[role="tab"]')[next]?.focus()
}
function scrollTabs(event: WheelEvent) {
  const strip = event.currentTarget as HTMLElement
  if (event.ctrlKey || event.deltaX || strip.scrollWidth <= strip.clientWidth) return
  event.preventDefault()
  strip.scrollLeft += event.deltaY * (event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : 1)
}
async function submit() {
  if (busy.value || resolvedSeed.value === undefined) return
  if (!title.value) {
    tab.value = 'base'
    error.value = { key: 'menu.invalid' }
    return
  }
  busy.value = true
  error.value = undefined
  try {
    const changes = { name: title.value, mode: mode.value }
    if (props.original) {
      const next = await configureWorld(props.original, props.revision!, changes, draft.value)
      emit('close', next.id)
    } else {
      const world: World = { ...changes, id, seed: resolvedSeed.value, night: night.value }
      emit('created', await create(world, draft.value))
    }
  } catch (e) {
    const message = failure(e)
    error.value =
      message.key === 'errors.unknown'
        ? { key: props.original ? 'errors.worldWrite' : 'menu.writeError' }
        : message
    busy.value = false
  }
}
onMounted(() => form.value?.focus())
</script>
<template>
  <form
    class="shelf browser-menu new-world"
    ref="form"
    tabindex="-1"
    @submit.prevent="submit"
    @keydown.esc.stop="!busy && emit('close')"
  >
    <h2>{{ t(original ? 'worldEditor.title' : 'menu.new') }}</h2>
    <div
      class="editor-tabs"
      role="tablist"
      :aria-label="t('worldEditor.title')"
      @wheel="scrollTabs"
      @keydown.left.prevent="moveTab"
      @keydown.right.prevent="moveTab"
      @keydown.home.prevent="moveTab"
      @keydown.end.prevent="moveTab"
    >
      <button
        v-for="(item, index) in tabs"
        :id="'editor-tab-' + index"
        :key="item.key"
        :data-kind="item.key"
        :title="item.title"
        type="button"
        role="tab"
        class="quiet"
        aria-controls="editor-panel"
        :disabled="busy"
        :aria-selected="tab === item.key"
        :tabindex="tab === item.key ? 0 : -1"
        @click="tab = item.key"
      >
        {{ item.title }}
      </button>
    </div>
    <div
      class="entries"
      role="tabpanel"
      id="editor-panel"
      :aria-labelledby="'editor-tab-' + tabs.findIndex((item) => item.key === tab)"
      :key="tab"
    >
      <template v-if="tab === 'mods' || tab === 'textures'">
        <WorldChoices
          v-if="draft"
          :kind="tab"
          :choices="choices"
          :world="id"
          :busy="busy"
          @toggle="toggle"
          @move="move"
          @version="switchVersion"
        />
        <p v-else role="alert">{{ t('packs.storage') }}</p>
      </template>
      <fieldset v-else :disabled="busy">
        <template v-if="tab === 'base'">
          <label
            >{{ t('menu.name') }}
            <input v-model="name" maxlength="48" @input="error = undefined" />
          </label>
          <small v-if="preview !== title">{{ t('menu.saveAs', { name: preview }) }}</small>
          <label
            >{{ t('menu.mode') }}
            <select v-model="mode">
              <option value="creative">{{ t('menu.creative') }}</option>
              <option value="survival">{{ t('menu.survival') }}</option>
            </select>
          </label>
          <label
            >{{ t('menu.seed') }}
            <input
              v-model="seed"
              :readonly="!!original"
              :placeholder="t('menu.seedHint')"
              :aria-invalid="resolvedSeed === undefined"
              spellcheck="false"
            />
          </label>
          <template v-if="!original">
            <small v-if="resolvedSeed === undefined" role="alert">{{ t('menu.seedLength') }}</small>
            <small v-else-if="seed && resolvedSeed !== seed">{{
              t('menu.seedValue', { seed: resolvedSeed })
            }}</small>
            <label class="toggle"
              ><input type="checkbox" v-model="night" />{{ t('menu.night') }}</label
            >
            <small v-if="checking">{{ t('diagnostics.checking') }}</small>
            <small v-else-if="missing">{{ t('menu.storageOnly') }}</small>
          </template>
        </template>
        <template v-else-if="selected">
          <label
            v-for="field in selected.options"
            :key="field.key"
            :class="{ toggle: field.type === 'boolean' }"
          >
            <input
              v-if="field.type === 'boolean'"
              type="checkbox"
              :checked="!!values(selected.entry, id)[field.key]"
              @change="adjust(selected.entry, field.key, $event)"
            />
            {{ field.label[i18n.global.locale.value] }}
            <template v-if="field.type === 'integer'">
              <output>{{ values(selected.entry, id)[field.key] }}</output>
              <input
                type="range"
                :aria-label="field.label[i18n.global.locale.value]"
                :min="field.min"
                :max="field.max"
                :value="values(selected.entry, id)[field.key]"
                @input="adjust(selected.entry, field.key, $event)"
              />
            </template>
          </label>
        </template>
      </fieldset>
    </div>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <div class="menu-buttons">
      <div>
        <button class="positive" :disabled="busy || resolvedSeed === undefined">
          {{ t(original ? 'settings.done' : 'menu.create') }}
        </button>
        <button type="button" data-back class="quiet" :disabled="busy" @click="emit('close')">
          {{ t('menu.cancel') }}
        </button>
      </div>
    </div>
  </form>
</template>
<style scoped>
.editor-tabs {
  display: flex;
  max-width: 96%;
  overflow-x: auto;
  flex: none;
  gap: calc(3 * var(--unit));
}
.editor-tabs button {
  flex: none;
  max-width: min(65vw, calc(152 * var(--unit)));
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
}
.editor-tabs button[aria-selected='true'] {
  color: #ffe297;
  box-shadow: inset 0 -3px #ffe297;
}
.new-world fieldset {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: calc(8 * var(--unit));
  text-align: left;
  font-size: calc(9 * var(--unit));
  margin: calc(12 * var(--unit)) 0;
}
.new-world .entries > .world-content {
  width: min(95%, calc(600 * var(--unit)));
  flex: 1;
  min-height: 0;
  text-align: left;
  font-size: calc(9 * var(--unit));
  margin: calc(6 * var(--unit)) 0;
}
.new-world fieldset label {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: calc(3 * var(--unit));
  margin: 0;
  overflow-wrap: anywhere;
}
.new-world fieldset label.toggle {
  grid-template-columns: auto minmax(0, 1fr);
  cursor: pointer;
}
.new-world fieldset input:not([type='checkbox']),
.new-world fieldset select {
  width: 100%;
  min-height: calc(20 * var(--unit));
}
.new-world fieldset input:read-only:not([type='checkbox'], [type='range']) {
  color: #c2cedc;
}
.new-world fieldset small {
  margin: calc(-5 * var(--unit)) 0 0;
  overflow-wrap: anywhere;
}
.shelf.new-world [role='alert'] {
  color: #ffaaa0;
}
.new-world input::placeholder {
  color: #aaa;
}
</style>
