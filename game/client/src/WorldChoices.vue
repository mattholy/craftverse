<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import builtinIcon from '../../builtin/trail/icon.png?inline'
import { t } from './i18n'
import { supportsSelection, type PackChoice } from './worldEditor'
import {
  displayEntries,
  displayName,
  enabled,
  hasSection,
  info,
  manifest,
  replacesBackpack,
  type Entry,
  type Section,
} from './ui/packs'

const props = defineProps<{
  choices: PackChoice[]
  world: string
  kind: Section
  busy: boolean
}>()
const emit = defineEmits<{
  toggle: [entry: Entry, kind: Section, value: boolean]
  move: [entry: Entry, delta: -1 | 1]
  version: [choice: PackChoice, version: string]
}>()
const base = __DEFAULT_PACK__
const lists = ref<HTMLElement>()
const resources = computed(() => props.kind === 'textures')
const columns = computed(() => {
  const { choices, world, kind } = props
  // Keep a row for a package whose selected revision lacks this section:
  // the user can still choose another revision before enabling it.
  const items = choices
    .filter((choice) => choice.versions.some((entry) => hasSection(entry.files, kind)))
    .map((choice) => {
      const files = choice.selected.files
      const versions = choice.versions.map((entry) => ({
        version: manifest(entry.files).version,
        compatible: supportsSelection(choice.selected, entry, world),
      }))
      const name = displayName(files)
      return {
        choice,
        versions,
        icon: info(files)?.icon ?? builtinIcon,
        available: hasSection(files, kind),
        name: kind === 'mods' && replacesBackpack(files) ? t('packs.backpack', { name }) : name,
      }
    })
  const selected = new Map(
    items
      .filter((item) => enabled(item.choice.selected, kind, world))
      .map((item) => [item.choice.selected, item]),
  )
  const active = displayEntries([...selected.keys()], kind, world).map(
    (entry) => selected.get(entry)!,
  )
  return [
    {
      side: 'available',
      items: items.filter((item) => !selected.has(item.choice.selected)),
      locked: false,
    },
    { side: 'active', items: active, locked: resources.value },
  ] as const
})

async function toggle(choice: PackChoice, add: boolean) {
  emit('toggle', choice.selected, props.kind, add)
  await nextTick()
  // The previous control was removed. Follow the pack to its new column.
  lists.value
    ?.querySelector<HTMLButtonElement>(
      `[data-package="${choice.id}"] [data-action="${add ? 'remove' : 'add'}"]`,
    )
    ?.focus()
}
async function move(choice: PackChoice, direction: 'up' | 'down') {
  emit('move', choice.selected, direction === 'up' ? -1 : 1)
  await nextTick()
  // When a row reaches either end, its previous arrow becomes disabled.
  const row = lists.value?.querySelector(`[data-package="${choice.id}"]`)
  const arrow =
    row?.querySelector<HTMLButtonElement>(`[data-action="${direction}"]:enabled`) ??
    row?.querySelector<HTMLButtonElement>('.priority button:enabled')
  arrow?.focus()
  arrow?.scrollIntoView?.({ block: 'nearest' })
}
</script>
<template>
  <div class="world-content" :data-kind="kind" ref="lists">
    <p v-if="resources" class="order">{{ t('worldTransfer.order') }}</p>
    <div class="columns">
      <section
        v-for="{ side, items, locked } in columns"
        :key="side"
        :data-side="side"
        :aria-label="t(`worldTransfer.${side}`)"
      >
        <h3>
          {{ t(`worldTransfer.${side}`) }}
          <span>{{ items.length + Number(locked) }}</span>
        </h3>
        <div class="stack">
          <p v-if="!items.length && !locked" class="empty">
            {{ t(side === 'active' ? 'worldTransfer.none' : 'worldTransfer.empty') }}
          </p>
          <div
            v-for="({ choice, versions, available, name, icon }, index) in items"
            :key="choice.id"
            :data-package="choice.id"
            class="choice"
          >
            <button
              type="button"
              class="transfer"
              :disabled="busy || !available"
              :data-action="side === 'active' ? 'remove' : 'add'"
              :aria-label="
                t(side === 'active' ? 'worldTransfer.remove' : 'worldTransfer.add', { name })
              "
              :title="t(side === 'active' ? 'worldTransfer.remove' : 'worldTransfer.add', { name })"
              @click="toggle(choice, side !== 'active')"
            >
              <svg viewBox="0 0 16 16" aria-hidden="true">
                <path d="M1 6h8V2l6 6-6 6v-4H1z" />
              </svg>
            </button>
            <img :src="icon" alt="" />
            <div class="details">
              <strong>{{ name }}</strong>
              <div class="version">
                <span v-if="choice.id !== name">{{ choice.id }}</span>
                <select
                  v-if="versions.length > 1"
                  :aria-label="t('worldEditor.version', { name })"
                  :value="manifest(choice.selected.files).version"
                  :disabled="busy"
                  @change="emit('version', choice, ($event.target as HTMLSelectElement).value)"
                >
                  <option
                    v-for="v in versions"
                    :key="v.version"
                    :value="v.version"
                    :disabled="!v.compatible"
                  >
                    {{ v.version }}
                  </option>
                </select>
                <span v-else>{{ manifest(choice.selected.files).version }}</span>
              </div>
              <small v-if="!available">{{ t('worldEditor.unavailable') }}</small>
              <small v-else-if="versions.some((v) => !v.compatible)">{{
                t('worldEditor.incompatible')
              }}</small>
            </div>
            <div v-if="locked" class="priority">
              <button
                v-for="direction in ['up', 'down'] as const"
                :key="direction"
                type="button"
                :data-action="direction"
                :aria-label="t(`worldTransfer.${direction}`, { name })"
                :title="t(`worldTransfer.${direction}`, { name })"
                :disabled="busy || (direction === 'up' ? index === 0 : index === items.length - 1)"
                @click="move(choice, direction)"
              >
                <svg viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M2 10l6-6 6 6-2 2-4-4-4 4z" />
                </svg>
              </button>
            </div>
          </div>
        </div>
        <div v-if="locked" data-builtin>
          <svg viewBox="0 0 16 16" aria-hidden="true">
            <path fill-rule="evenodd" d="M4 7V3h2V1h4v2h2v4h2v8H2V7zm2 0h4V3H6zm1 3v3h2v-3z" />
          </svg>
          <div>
            {{ t('packs.defaultName', { name: base.name }) }}
            <small>{{ t('worldTransfer.locked') }}</small>
          </div>
        </div>
      </section>
    </div>
  </div>
</template>
<style scoped>
.world-content {
  container-type: inline-size;
  display: flex;
  flex-direction: column;
  min-height: 0;
  gap: 0.7em;
}
.world-content p {
  margin: 0;
  text-align: center;
  font-size: 0.9em;
}
.columns {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 1em;
  min-height: 0;
  flex: 1;
}
section {
  display: flex;
  flex-direction: column;
  min-height: 0;
  background: #080d1c9c;
  border: 2px solid #0008;
}
h3 {
  flex: none;
  margin: 0;
  padding: 0.55em 0.8em;
  display: flex;
  justify-content: space-between;
  background: #0005;
  border-bottom: 2px solid #ffffff38;
  font: inherit;
}
[data-side='active'] h3 {
  color: #ffe297;
}
.stack {
  flex: 1;
  min-height: 0;
  overflow-y: auto;
  scrollbar-color: #afbac8 #0005;
  overscroll-behavior: contain;
}
.stack .empty {
  margin: 1.4em 0.5em;
  color: #c2cedc;
}
.choice,
[data-builtin] {
  display: flex;
  gap: 0.65em;
  align-items: center;
  padding: 0.65em;
  overflow-wrap: anywhere;
}
.choice {
  border-bottom: 1px solid #ffffff30;
}
.choice:is(:hover, :focus-within) {
  background: #ffffff12;
}
.choice img {
  width: 2.8em;
  height: 2.8em;
  object-fit: contain;
  image-rendering: pixelated;
}
.details {
  flex: 1;
  min-width: 0;
}
.version {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 0.25em 0.8em;
  color: #c2cedc;
  margin-top: 0.25em;
  font-size: 0.85em;
}
.choice select {
  width: auto;
  max-width: 100%;
  min-width: min(6em, 100%);
  padding: 0.25em 0.55em;
}
.choice select option:disabled {
  color: #aaa;
  cursor: default;
}
[data-side='available'] .transfer {
  order: 1;
}
.choice button {
  flex: none;
  display: grid;
  place-items: center;
  padding: 0;
  width: 2.4em;
  min-height: 2.4em;
}
.world-content svg {
  display: block;
  width: 1.3em;
  height: 1.3em;
  flex: none;
  fill: currentColor;
  filter: drop-shadow(1px 2px #0009);
}
[data-action='remove'] svg,
[data-action='down'] svg {
  transform: rotate(180deg);
}
.priority {
  display: grid;
  gap: 0.15em;
}
.priority button {
  width: 2em;
  min-height: 1.7em;
}
[data-builtin] {
  background: #0004;
  border-top: 2px solid #ffffff38;
  color: #d5dfed;
}
[data-builtin] svg {
  margin-inline: 0.5em;
}
@container (max-width: 40em) {
  .columns {
    gap: 0.45em;
  }
  .choice {
    gap: 0.4em;
    padding: 0.4em;
  }
  .choice img {
    width: 2em;
    height: 2em;
  }
}
@container (max-width: 30em) {
  .columns {
    grid-template-columns: minmax(0, 1fr);
    grid-template-rows: repeat(2, minmax(0, 1fr));
  }
  [data-action='add'] svg {
    transform: rotate(90deg);
  }
  [data-action='remove'] svg {
    transform: rotate(-90deg);
  }
}
</style>
