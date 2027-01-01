<script setup lang="ts">
import { ref, shallowRef } from 'vue'
import { t, type Message } from './i18n'
import { activeContent, library, updateLibrary, type Entry, type Section } from './ui/packs'
import { choosePack } from './worldEditor'
import WorldChoices from './WorldChoices.vue'

const props = defineProps<{
  world: string
  validate: (mods: ReturnType<typeof activeContent>['mods']) => Message | undefined
}>()
const emit = defineEmits<{ change: [] }>()
const entries = shallowRef<Entry[]>([])
const busy = ref(false)
const problem = ref<Message>()
try {
  entries.value = library()
} catch {
  problem.value = { key: 'packs.storage' }
}
async function toggle(entry: Entry, kind: Section, event: Event) {
  const input = event.target as HTMLInputElement
  const checked = input.checked
  busy.value = true
  problem.value = undefined
  try {
    entries.value = await updateLibrary((items) => {
      choosePack(items, props.world, entry, kind, checked)
      problem.value = props.validate(activeContent(props.world, items).mods)
      if (problem.value) throw new Error()
    })
    emit('change')
  } catch {
    input.checked = !checked
    problem.value ??= { key: 'settings.worldWriteError' }
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <WorldChoices :entries="entries" :world="world" :busy="busy" @toggle="toggle" />
  <p v-if="problem" role="alert">{{ t(problem) }}</p>
</template>
<style scoped>
[role='alert'] {
  color: #ffb2a1;
}
</style>
