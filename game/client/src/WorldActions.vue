<script setup lang="ts">
import { shallowRef, ref } from 'vue'
import type { Play } from './generated/gpu.js'
import { t } from './i18n'

const props = defineProps<{ host: Play; label: (key: string) => string }>()
const emit = defineEmits<{ change: [] }>()
const command = (value: unknown) => props.host.command(props.host.epoch(), JSON.stringify(value))
const view = shallowRef<{ instance: string; travel: string[]; gate: boolean }>()
const sky = shallowRef<{ night: boolean; rain: boolean; rest: boolean }>()
const refused = ref<string>()
function refresh() {
  view.value = JSON.parse(command('atlas'))
  sky.value = JSON.parse(command('climate'))
}
function run(travel?: string, entry = false) {
  if (command(travel ? { travel, entry } : 'rest') !== 'ok') {
    refused.value = travel
    return
  }
  refused.value = undefined
  refresh()
  emit('change')
}
function toggle(event: Event) {
  if ((event.target as HTMLDetailsElement).open) refresh()
}
</script>
<template>
  <details class="world-actions" @toggle="toggle">
    <summary>{{ t('fieldMap.world') }}</summary>
    <strong v-if="view">{{ label(view.instance) }}</strong>
    <p v-if="sky">
      {{ t(sky.night ? 'fieldMap.night' : 'fieldMap.day') }} ·
      {{ t(sky.rain ? 'fieldMap.rain' : 'fieldMap.clear') }}
    </p>
    <button v-if="sky?.rest" @click="run()">{{ t('fieldMap.rest') }}</button>
    <template v-if="view?.travel.length">
      <button
        v-for="id in view.travel.filter((id) => id !== view?.instance)"
        :key="id"
        :data-travel="id"
        @click="run(id)"
      >
        {{ t('fieldMap.travel', { name: label(id) }) }}
      </button>
      <p v-if="view.gate">{{ t('fieldMap.gate') }}</p>
      <p v-if="refused" role="alert">
        {{ t('fieldMap.refused') }}
        <button @click="run(refused, true)">
          {{ t('fieldMap.entry', { name: label(refused) }) }}
        </button>
      </p>
    </template>
  </details>
</template>
<style scoped>
button {
  margin: 3px;
}
</style>
