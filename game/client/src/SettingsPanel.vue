<script setup lang="ts">
import { ref } from 'vue'
import { t, type Message } from './i18n'
import { defaults, directions, settingsKey, valid, type Settings } from './settings'
const props = defineProps<{ settings: Settings }>()
const emit = defineEmits<{ save: [settings: Settings]; close: [] }>()
const draft = ref({ ...props.settings })
const error = ref<Message['key']>()
const keys = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
  .map((c) => 'Key' + c)
  .concat(['ArrowUp', 'ArrowLeft', 'ArrowDown', 'ArrowRight'])
function save() {
  if (!valid(draft.value)) {
    error.value = 'settings.conflict'
    return
  }
  try {
    localStorage.setItem(settingsKey, JSON.stringify(draft.value))
    emit('save', { ...draft.value })
    emit('close')
  } catch {
    error.value = 'settings.error'
  }
}
</script>
<template>
  <form class="shelf" @submit.prevent="save">
    <h2>{{ t('settings.title') }}</h2>
    <div class="bindings">
      <label v-for="k in directions" :key="k"
        >{{ t(`settings.${k}`)
        }}<select v-model="draft[k]">
          <option v-for="key in keys" :key="key" :value="key">{{ key.replace('Key', '') }}</option>
        </select></label
      >
    </div>
    <label v-for="k in ['sensitivity', 'volume', 'deadzone'] as const" :key="k"
      >{{ t(`settings.${k}`, { value: draft[k] })
      }}<input
        v-model.number="draft[k]"
        type="range"
        :min="k === 'sensitivity' ? 25 : 0"
        :max="k === 'sensitivity' ? 250 : k === 'volume' ? 100 : 80"
        step="5"
    /></label>
    <label
      >{{ t('settings.curve')
      }}<select v-model="draft.curve">
        <option :value="1">{{ t('settings.linear') }}</option>
        <option :value="2">{{ t('settings.quadratic') }}</option>
      </select></label
    >
    <label
      >{{ t('settings.confirm')
      }}<select v-model="draft.confirm">
        <option :value="0">{{ t('settings.south') }}</option>
        <option :value="1">{{ t('settings.east') }}</option>
      </select></label
    >
    <label>{{ t('settings.swap') }}<input v-model="draft.swap" type="checkbox" /></label>
    <label>{{ t('settings.invert') }}<input v-model="draft.invert" type="checkbox" /></label>
    <label
      >{{ t('settings.theme') }}
      <select v-model="draft.theme">
        <option value="default">{{ t('settings.standard') }}</option>
        <option value="pine">{{ t('settings.pine') }}</option>
      </select>
    </label>
    <label>{{ t('settings.trail') }}<input v-model="draft.trail" type="checkbox" /></label>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <div class="actions">
      <button>{{ t('settings.save') }}</button
      ><button type="button" class="quiet" @click="draft = { ...defaults }">
        {{ t('settings.reset') }}</button
      ><button data-back type="button" class="quiet" @click="$emit('close')">
        {{ t('menu.cancel') }}
      </button>
    </div>
  </form>
</template>
<style scoped>
.bindings {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 4px 20px;
}
.shelf label {
  margin: 8px 0;
}
</style>
