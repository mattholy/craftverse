<script setup lang="ts">
import GameDialog from './GameDialog.vue'
import FileField from './FileField.vue'
import { shallowRef, ref } from 'vue'
import { inspect, importWorld } from './importer'
import { spaceError } from './quota'
import { t, type Message } from './i18n'
const emit = defineEmits<{ close: [id?: string] }>()
const file = shallowRef<File>()
const preview = shallowRef<Awaited<ReturnType<typeof inspect>>>()
const busy = ref(false)
const migrate = ref(false)
const problem = ref<Message['key']>()
async function run(operation: () => Promise<void>) {
  busy.value = true
  problem.value = undefined
  try {
    await operation()
  } catch (e) {
    problem.value = spaceError(e)
      ? 'errors.quota'
      : e instanceof Error && e.message === 'cv:dependency'
        ? 'errors.dependency'
        : e instanceof Error && e.message === 'cv:reference'
          ? 'errors.reference'
          : e instanceof Error && e.message === 'cv:conflict'
            ? 'errors.conflict'
            : 'errors.archive'
  } finally {
    busy.value = false
  }
}
function choose(event: Event) {
  preview.value = undefined
  migrate.value = false
  file.value = (event.target as HTMLInputElement).files?.[0]
  if (file.value)
    void run(async () => {
      preview.value = await inspect(file.value!)
    })
}
async function submit() {
  const id = await importWorld(file.value!, migrate.value)
  emit('close', id)
}
</script>
<template>
  <GameDialog
    :title="t('menu.import')"
    :back="t('menu.cancel')"
    :busy="busy"
    @close="emit('close')"
  >
    <fieldset :disabled="busy">
      <label>{{ t('menu.archive') }}<FileField accept=".cvworld" @change="choose" /></label>
      <template v-if="preview">
        <strong>{{ preview.world.name }}</strong>
        <p>
          {{
            t('menu.summary', {
              mode: t(preview.world.mode === 'creative' ? 'menu.creative' : 'menu.survival'),
              seed: preview.world.seed,
            })
          }}
        </p>
        <label v-if="preview.mode === 'migration'"
          >{{ t('menu.migrate') }}<input type="checkbox" v-model="migrate"
        /></label>
        <button @click="run(submit)">{{ t(migrate ? 'menu.original' : 'menu.copy') }}</button>
      </template>
      <p v-if="problem" role="alert">{{ t(problem) }}</p>
    </fieldset>
  </GameDialog>
</template>
<style scoped>
fieldset {
  display: grid;
  gap: calc(6 * var(--unit));
  text-align: center;
}
label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  text-align: start;
}
p {
  margin: 0;
}
button {
  font: inherit;
  width: 100%;
}
</style>
