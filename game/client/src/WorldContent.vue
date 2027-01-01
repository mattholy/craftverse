<script setup lang="ts">
import { computed, ref, shallowRef } from 'vue'
import { t, type Message } from './i18n'
import {
  activeContent,
  displayEntries,
  displayName,
  library,
  manifest,
  replacesBackpack,
  updateLibrary,
  type Entry,
} from './ui/packs'

const props = defineProps<{
  world: string
  validate: (mods: ReturnType<typeof activeContent>['mods']) => Message | undefined
}>()
const emit = defineEmits<{ change: [] }>()
const entries = shallowRef<Entry[]>([])
const baseName = __DEFAULT_PACK__.name
const busy = ref(false)
const problem = ref<Message>()
try {
  entries.value = library()
} catch {
  problem.value = { key: 'packs.storage' }
}
const groups = computed(() =>
  (['mods', 'textures'] as const).map((kind) => ({
    kind,
    items: displayEntries(entries.value, kind),
  })),
)
async function toggle(entry: Entry, event: Event) {
  const input = event.target as HTMLInputElement
  const { id } = manifest(entry.files)
  const enabled = input.checked

  busy.value = true
  problem.value = undefined
  try {
    entries.value = await updateLibrary((items) => {
      const item = items.find((e) => manifest(e.files).id === id)
      if (!item) throw new Error()
      item.worlds = item.worlds.filter((w) => w !== props.world)
      if (enabled) {
        item.worlds.push(props.world)
        problem.value = props.validate(activeContent(props.world, items).mods)
        if (problem.value) throw new Error()
      }
    })
    emit('change')
  } catch {
    input.checked = !enabled
    problem.value ??= { key: 'settings.worldWriteError' }
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <div class="world-content">
    <template v-for="{ kind, items } in groups" :key="kind">
      <h3>{{ t(`settings.${kind}`) }}</h3>
      <label v-for="item in items" :key="manifest(item.files).id">
        {{
          replacesBackpack(item.files)
            ? t('packs.backpack', { name: displayName(item.files) })
            : displayName(item.files)
        }}
        <input
          type="checkbox"
          :checked="item.worlds.includes(world)"
          :disabled="busy"
          @change="toggle(item, $event)"
        />
      </label>
      <label v-if="kind === 'textures'" class="builtin">
        {{ t('packs.defaultName', { name: baseName }) }}
        <small>{{ t('packs.always') }}</small>
        <input type="checkbox" checked disabled />
      </label>
      <small v-else-if="!items.length">{{ t('packs.noMods') }}</small>
    </template>
    <p v-if="problem" role="alert">{{ t(problem) }}</p>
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
label {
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
[role='alert'] {
  color: #ffb2a1;
}
</style>
