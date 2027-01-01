<script setup lang="ts">
import { computed, ref } from 'vue'
import builtinIcon from '../../builtin/trail/icon.png?inline'
import { i18n, t } from './i18n'
import {
  displayEntries,
  displayName,
  enabled,
  fieldSection,
  fields,
  info,
  manifest,
  values,
  type Entry,
  type Section,
} from './ui/packs'

const props = defineProps<{
  world: string
  entries?: Entry[]
  kind?: Section
}>()
interface Item {
  id: string
  name: string
  version: string
  icon?: string
  entry?: Entry
}
const groups = computed(() =>
  (['mods', 'textures'] as const).map((kind) => {
    const items: Item[] = displayEntries(props.entries ?? [], kind, props.world)
      .filter((entry) => enabled(entry, kind, props.world))
      .map((entry) => {
        const { files } = entry
        const { id, version } = manifest(files)
        return {
          id,
          version,
          entry,
          name: displayName(files),
          icon: info(files)?.icon ?? builtinIcon,
        }
      })
    if (kind === 'textures')
      items.push({
        id: '',
        name: t('packs.defaultName', { name: __DEFAULT_PACK__.name }),
        version: t('packs.always'),
      })
    return { kind, title: t(kind === 'mods' ? 'settings.mods' : 'worldTransfer.resources'), items }
  }),
)
const category = ref<Section>(groups.value[0]!.items.length ? 'mods' : 'textures')
const group = computed(() => groups.value.find((g) => g.kind === (props.kind ?? category.value))!)
const query = ref('')
const selection = ref<string>()
const matches = computed(() => {
  const text = query.value.trim().toLowerCase()
  return group.value.items.filter(
    (item) => !text || item.name.toLowerCase().includes(text) || item.id.includes(text),
  )
})
const selected = computed(
  () => matches.value.find((item) => item.id === selection.value) ?? matches.value[0],
)
// Only resolve fields for the displayed section of the selected package.
const options = computed(() => {
  const entry = selected.value?.entry
  if (!entry) return []
  const settings = values(entry, props.world)
  return fields(entry.files)
    .filter((field) => fieldSection(field) === group.value.kind)
    .map((field) => {
      const value = settings[field.key]
      return {
        key: field.key,
        label: field.label[i18n.global.locale.value],
        value:
          typeof value === 'boolean'
            ? t(value ? 'diagnostics.enabled' : 'diagnostics.disabled')
            : value,
      }
    })
})
function changeGroup(kind: Section) {
  if (kind === category.value) return
  category.value = kind
  query.value = ''
  selection.value = undefined
}
const list = ref<HTMLElement>()
const details = ref<HTMLElement>()
function navigate(event: KeyboardEvent) {
  const rows = list.value!.querySelectorAll('button')
  const index = matches.value.indexOf(selected.value!)
  const target =
    event.key === 'Home'
      ? 0
      : event.key === 'End'
        ? rows.length - 1
        : index + (event.key === 'ArrowUp' ? -1 : 1)
  rows[target]?.focus()
}
</script>

<template>
  <section class="world-content readonly-packs" :aria-label="t('pausedWorld.content')">
    <p v-if="!entries" role="alert">{{ t('packs.storage') }}</p>
    <template v-else>
      <div v-if="!kind" class="categories" role="group" :aria-label="t('pausedWorld.content')">
        <button
          v-for="g in groups"
          :key="g.kind"
          :data-kind="g.kind"
          type="button"
          :aria-pressed="g.kind === category"
          @click="changeGroup(g.kind)"
        >
          {{ g.title }} <small>{{ g.items.length }}</small>
        </button>
      </div>
      <div
        class="panes"
        data-pad-panes
        :key="group.kind"
        :class="{ compact: groups.every((g) => g.items.length <= 3) }"
      >
        <div v-if="group.items.length" class="browser">
          <input
            v-if="group.items.length > 5"
            type="search"
            v-model="query"
            :aria-label="t('pausedWorld.search')"
            :placeholder="t('pausedWorld.search')"
            @input="selection = undefined"
            @keydown.enter.prevent="list?.querySelector('button')?.focus()"
          />
          <div
            class="pack-list"
            :key="query"
            ref="list"
            role="listbox"
            :aria-label="group.title"
            @keydown.up.prevent="navigate"
            @keydown.down.prevent="navigate"
            @keydown.home.prevent="navigate"
            @keydown.end.prevent="navigate"
          >
            <button
              v-for="item in matches"
              :key="item.id"
              :data-id="item.id"
              type="button"
              role="option"
              :aria-selected="item === selected"
              :tabindex="item === selected ? 0 : -1"
              :title="item.name"
              @focus="selection = item.id"
              @click="selection = item.id"
              @keydown.right.prevent="details?.focus()"
            >
              <img v-if="item.icon" alt="" :src="item.icon" />
              <svg v-else viewBox="0 0 32 32" aria-hidden="true">
                <path fill="#b1d885" d="M2 9 16 2l14 7-14 7z" />
                <path fill="#b4865e" d="M2 9l14 7v14L2 23z" />
                <path fill="#875e45" d="m16 16 14-7v14l-14 7z" />
                <path fill="#7ab351" d="M2 9l14 7v5L2 14z" />
                <path fill="#58863b" d="m16 16 14-7v5l-14 7z" />
              </svg>
              <span
                >{{ item.name }}<small>{{ item.version }}</small></span
              >
            </button>
          </div>
        </div>
        <article
          v-if="selected"
          ref="details"
          :key="selected.id"
          :data-package="selected.id"
          :aria-label="selected.name"
          tabindex="0"
          data-pad-scroll
          @keydown.left.prevent="
            list?.querySelector<HTMLButtonElement>('[aria-selected=true]')?.focus()
          "
        >
          <header>
            {{ selected.name }}
            <small v-if="selected.entry">{{ selected.id }} · {{ selected.version }}</small>
          </header>
          <dl v-if="options.length">
            <template v-for="option in options" :key="option.key">
              <dt>{{ option.label }}</dt>
              <dd>{{ option.value }}</dd>
            </template>
          </dl>
          <small v-else>{{
            t(selected.entry ? 'pausedWorld.noSettings' : 'worldTransfer.locked')
          }}</small>
        </article>
        <p v-else role="status">
          {{ t(group.items.length ? 'packs.noMatch' : 'worldTransfer.none') }}
        </p>
      </div>
      <small class="readonly-note">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            fill="currentColor"
            fill-rule="evenodd"
            d="M4 7V3h2V1h4v2h2v4h2v8H2V7zm2 0h4V3H6zm1 3v3h2v-3z"
          />
        </svg>
        {{ t('pausedWorld.readOnly') }}
      </small>
    </template>
  </section>
</template>
<style scoped>
.readonly-packs {
  container-type: inline-size;
  display: flex;
  flex-direction: column;
  width: min(100%, 48em);
  margin-inline: auto;
  gap: 0.65em;
  min-height: 0;
  overflow-wrap: anywhere;
  text-align: left;
}
.categories {
  display: flex;
  gap: 0.4em;
}
.categories button {
  flex: 1;
  min-width: 0;
  font: inherit;
  padding: 0.35em;
}
.categories button[aria-pressed='true'] {
  color: #ffe297;
  box-shadow: inset 0 -3px #ffe297;
}
.categories small {
  margin-left: 0.4em;
  font-size: 0.9em;
}
.panes {
  display: grid;
  grid-template-columns: minmax(0, 2fr) minmax(0, 3fr);
  grid-template-rows: minmax(0, 1fr);
  gap: 0.65em;
  height: min(21em, calc(42dvh / var(--menu-scale)));
  min-height: 7em;
}
.panes.compact {
  max-height: 12em;
}
.panes p {
  align-self: center;
  text-align: center;
  color: #c2cedc;
}
.panes p:only-child {
  grid-area: 1 / 1 / -1 / -1;
}
.browser {
  display: flex;
  flex-direction: column;
  min-height: 0;
  gap: 0.4em;
}
.browser input {
  box-sizing: border-box;
  min-width: 0;
  width: 100%;
  padding: 0.35em 0.5em;
}
.pack-list,
article {
  overflow: auto;
  overscroll-behavior: contain;
  scrollbar-color: #999 #101015;
  background: #09091094;
  border: 1px solid #0009;
  box-shadow: inset 0 1px #ffffff14;
}
.pack-list {
  flex: 1;
}
.pack-list button[role='option'] {
  display: flex;
  align-items: center;
  gap: 0.65em;
  width: 100%;
  min-width: 0;
  font: inherit;
  line-height: 1.35;
  text-align: left;
  padding: 0.55em;
  border: 0;
  border-bottom: 1px solid #fff2;
  border-image: none;
  background: transparent;
  box-shadow: none;
}
.pack-list button[aria-selected='true'] {
  background: #ffffff14;
  box-shadow: inset 3px 0 #ffe297;
  color: #ffe297;
}
.pack-list button:is(:focus-visible, :hover),
article:focus-visible {
  outline: 2px solid white;
  outline-offset: -2px;
}
.pack-list :is(img, svg) {
  flex: none;
  width: 2.1em;
  height: 2.1em;
  object-fit: contain;
  image-rendering: pixelated;
}
.pack-list span {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
article {
  padding: 0.8em 1em;
}
header {
  color: #ffe297;
  padding-bottom: 0.65em;
  border-bottom: 1px solid #fff3;
  margin-bottom: 0.65em;
}
.panes small,
dt {
  display: block;
  color: #c2cedc;
}
dl {
  display: grid;
  grid-template-columns: minmax(0, 1fr) fit-content(48%);
  gap: 0.6em;
  margin: 0;
}
dd {
  margin: 0;
  text-align: right;
}
.readonly-note {
  display: flex;
  gap: 0.45em;
  color: #c2cedc;
  line-height: 1.4;
}
.readonly-note svg {
  flex: none;
  width: 1em;
  height: 1em;
  margin-top: 0.15em;
}
@container (max-width: 33em) {
  .panes {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
    height: min(28em, calc(51dvh / var(--menu-scale)));
    min-height: 14em;
  }
  .panes.compact {
    max-height: 21em;
  }
}
</style>
