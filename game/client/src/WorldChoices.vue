<script setup lang="ts">
import { computed } from 'vue'
import { t } from './i18n'
import { supportsSelection, type PackChoice } from './worldEditor'
import {
  displayName,
  enabled,
  hasSection,
  manifest,
  replacesBackpack,
  type Entry,
  type Section,
} from './ui/packs'

const props = defineProps<{
  choices: PackChoice[]
  world: string
  busy: boolean
}>()
const emit = defineEmits<{
  toggle: [entry: Entry, kind: Section, event: Event]
  version: [choice: PackChoice, version: string]
}>()
const baseName = __DEFAULT_PACK__.name
const groups = computed(() =>
  (['mods', 'textures'] as const).map((kind) => {
    const items = props.choices
      .filter((choice) => choice.versions.some((entry) => hasSection(entry.files, kind)))
      .map((choice) => {
        const files = choice.selected.files
        const versions = choice.versions.map((entry) => ({
          version: manifest(entry.files).version,
          compatible: supportsSelection(choice.selected, entry, props.world),
        }))
        return {
          choice,
          versions,
          available: hasSection(files, kind),
          name: displayName(files),
          replaces: kind === 'mods' && replacesBackpack(files),
        }
      })
    return { kind, items: kind === 'textures' ? items.reverse() : items }
  }),
)
</script>
<template>
  <div class="world-content">
    <section
      v-for="{ kind, items } in groups"
      :key="kind"
      :data-kind="kind"
      :aria-label="t(`settings.${kind}`)"
    >
      <h3>{{ t(`settings.${kind}`) }}</h3>
      <div
        v-for="{ choice, versions, available, name, replaces } in items"
        :key="choice.id"
        :data-package="choice.id"
        class="choice"
      >
        <label :class="{ unavailable: !available }">
          <input
            type="checkbox"
            :checked="enabled(choice.selected, kind, world)"
            :disabled="busy || !available"
            @change="emit('toggle', choice.selected, kind, $event)"
          />
          <span>{{ replaces ? t('packs.backpack', { name }) : name }}</span>
        </label>
        <select
          v-if="versions.length > 1"
          :aria-label="t('worldEditor.version', { name })"
          :value="manifest(choice.selected.files).version"
          :disabled="busy"
          @change="emit('version', choice, ($event.target as HTMLSelectElement).value)"
        >
          <option
            v-for="{ version, compatible } in versions"
            :key="version"
            :value="version"
            :disabled="!compatible"
          >
            {{ version }}
          </option>
        </select>
        <small v-else>{{ manifest(choice.selected.files).version }}</small>
        <small v-if="!available" class="hint">{{ t('worldEditor.unavailable') }}</small>
        <small v-else-if="versions.some((v) => !v.compatible)" class="hint">{{
          t('worldEditor.incompatible')
        }}</small>
      </div>
      <label v-if="kind === 'textures'" class="builtin">
        <input type="checkbox" checked disabled />
        {{ t('packs.defaultName', { name: baseName }) }}
        <small>{{ t('packs.always') }}</small>
      </label>
      <small v-else-if="!items.length">{{ t('packs.noMods') }}</small>
    </section>
  </div>
</template>
<style scoped>
h3 {
  color: #ffe297;
  font: inherit;
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 10px 0;
}
h3::before,
h3::after {
  content: '';
  flex: 1;
  border-top: 2px solid #fff5;
  box-shadow: 0 2px #0008;
}
.choice {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto;
  align-items: center;
  column-gap: 0.75em;
  padding-block: 0.25em;
}
.choice select {
  width: auto;
  max-width: 14em;
  min-width: 6em;
}
.choice select option:disabled {
  color: #aaa;
  cursor: default;
}
.world-content label {
  display: flex;
  align-items: center;
  justify-content: start;
  overflow-wrap: anywhere;
  gap: 0.5em;
  margin: 0;
  text-align: left;
  min-height: 2em;
  cursor: pointer;
}
.world-content label.builtin,
.world-content label.unavailable {
  cursor: default;
}
.unavailable {
  color: #c2cedc;
}
.world-content small {
  margin: 0;
}
.builtin small {
  margin-left: auto;
}
.hint {
  grid-column: 1 / -1;
  padding-left: 2.1em;
}
input {
  width: 1.25em;
  height: 1.25em;
  flex: none;
  font: inherit;
  accent-color: #ffe297;
}
</style>
