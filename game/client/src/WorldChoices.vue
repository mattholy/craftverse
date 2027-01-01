<script setup lang="ts">
import { computed } from 'vue'
import { t } from './i18n'
import {
  displayEntries,
  displayName,
  enabled,
  manifest,
  packKey,
  replacesBackpack,
  type Entry,
  type Section,
} from './ui/packs'

const props = defineProps<{
  entries: Entry[]
  world: string
  busy: boolean
}>()
const emit = defineEmits<{ toggle: [entry: Entry, kind: Section, event: Event] }>()
const baseName = __DEFAULT_PACK__.name
const versions = computed(() => {
  const seen = new Set<string>()
  const multiple = new Set<string>()
  for (const entry of props.entries) {
    const { id } = manifest(entry.files)
    if (seen.has(id)) multiple.add(id)
    seen.add(id)
  }
  return multiple
})
const groups = computed(() =>
  (['mods', 'textures'] as const).map((kind) => ({
    kind,
    items: displayEntries(props.entries, kind),
  })),
)
</script>
<template>
  <div class="world-content">
    <template v-for="{ kind, items } in groups" :key="kind">
      <h3>{{ t(`settings.${kind}`) }}</h3>
      <label v-for="item in items" :key="packKey(item.files)">
        {{
          kind === 'mods' && replacesBackpack(item.files)
            ? t('packs.backpack', { name: displayName(item.files) })
            : displayName(item.files)
        }}
        <span v-if="versions.has(manifest(item.files).id)" class="version">
          {{ manifest(item.files).version }}
        </span>
        <input
          type="checkbox"
          :checked="enabled(item, kind, world)"
          :disabled="busy"
          @change="emit('toggle', item, kind, $event)"
        />
      </label>
      <label v-if="kind === 'textures'" class="builtin">
        {{ t('packs.defaultName', { name: baseName }) }}
        <small>{{ t('packs.always') }}</small>
        <input type="checkbox" checked disabled />
      </label>
      <small v-else-if="!items.length">{{ t('packs.noMods') }}</small>
    </template>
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
.world-content label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  text-align: left;
  min-height: 2em;
  cursor: pointer;
}
.builtin {
  cursor: default;
}
.version,
.builtin small {
  margin-left: auto;
}
input {
  width: 1.25em;
  height: 1.25em;
  flex: none;
  font: inherit;
  accent-color: #ffe297;
}
</style>
