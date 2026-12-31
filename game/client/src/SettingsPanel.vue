<script setup lang="ts">
import { ref } from 'vue'
import { t, type Message } from './i18n'
import type { PackAction } from './packActions'
import {
  distances,
  budgets,
  defaults,
  controls,
  padCodes,
  settingsKey,
  valid,
  type Settings,
} from './settings'
const props = defineProps<{
  settings: Settings
  horizon?: { requested: number; actual: number; budget: number }
  actions?: PackAction[]
}>()
const emit = defineEmits<{ save: [settings: Settings]; close: [] }>()
function copy(settings: Settings) {
  const bindings = { ...settings.bindings }
  for (const action of props.actions ?? []) {
    const value = bindings[action.id]
    bindings[action.id] = {
      key: typeof value?.key === 'string' ? value.key : '',
      pad: typeof value?.pad === 'string' ? value.pad : '',
    }
  }
  return { ...settings, bindings }
}
const draft = ref(copy(props.settings))
const error = ref<Message['key']>()
const keys = [...'ABCDEFGHIJKLMNOPQRSTUVWXYZ']
  .map((c) => 'Key' + c)
  .concat(['ArrowUp', 'ArrowLeft', 'ArrowDown', 'ArrowRight'])
function save() {
  if (
    !valid(
      draft.value,
      props.actions?.map((a) => a.id),
    )
  ) {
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
  <form class="shelf config" @submit.prevent="save" @keydown.esc.stop.prevent="emit('close')">
    <h2>{{ t('settings.title') }}</h2>
    <h3>{{ t('settings.input') }}</h3>
    <div class="bindings">
      <label v-for="k in controls" :key="k"
        >{{ t(`settings.${k}`)
        }}<select v-model="draft[k]">
          <option v-for="key in k === 'jump' ? ['Space', ...keys] : keys" :key="key" :value="key">
            {{ key === 'Space' ? t('settings.space') : key.replace('Key', '') }}
          </option>
        </select></label
      >
      <label>{{ t('settings.mouse') }}<input v-model="draft.mouse" type="checkbox" /></label>
      <label>{{ t('settings.invert') }}<input v-model="draft.invert" type="checkbox" /></label>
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
    </div>
    <h3>{{ t('settings.interface') }}</h3>
    <div class="bindings">
      <label
        >{{ t('settings.quality') }}
        <select v-model="draft.quality">
          <option v-for="k in ['economy', 'balanced', 'fine'] as const" :key="k" :value="k">
            {{ t(`settings.${k}`) }}
          </option>
        </select>
      </label>
      <label
        >{{ t('settings.distance') }}
        <select v-model="draft.distance">
          <option v-for="d in distances" :key="d" :value="d">
            {{ t(`settings.tier${d}`, { km: (d * 16) / 1000 }) }}
          </option>
        </select>
      </label>
      <label
        >{{ t('settings.budget')
        }}<select v-model="draft.budget">
          <option v-for="b in budgets" :key="b" :value="b">
            {{ t('settings.kib', { value: b }) }}
          </option>
        </select></label
      >
      <output v-if="horizon">{{ t('settings.range', horizon) }}</output>
      <label>{{ t('settings.fps') }}<input type="checkbox" v-model="draft.fps" /></label>
      <label
        >{{ t('settings.scale', { value: draft.scale })
        }}<input type="range" min="75" max="150" step="25" v-model.number="draft.scale"
      /></label>
      <label>{{ t('settings.reduce') }}<input type="checkbox" v-model="draft.reduce" /></label>
      <label>{{ t('settings.cues') }}<input type="checkbox" v-model="draft.cues" /></label>
      <label
        >{{ t('settings.theme') }}
        <select v-model="draft.theme">
          <option value="default">{{ t('settings.standard') }}</option>
          <option value="pine">{{ t('settings.pine') }}</option>
        </select>
      </label>
      <label>{{ t('settings.trail') }}<input v-model="draft.trail" type="checkbox" /></label>
    </div>
    <template v-if="actions?.length">
      <h3>{{ t('settings.bindings') }}</h3>
      <div class="bindings" v-for="a in actions" :key="a.id">
        <label
          >{{ a.label() }} · {{ t('settings.control')
          }}<select v-model="draft.bindings[a.id]!.key">
            <option value="">{{ t('settings.unbound') }}</option>
            <option value="Mouse1">{{ t('settings.mouseMid') }}</option>
            <option v-for="k in keys.slice(0, 26)" :key="k" :value="k">{{ k.slice(3) }}</option>
          </select></label
        >
        <label
          >{{ a.label() }} · {{ t('settings.controller')
          }}<select v-model="draft.bindings[a.id]!.pad">
            <option value="">{{ t('settings.unbound') }}</option>
            <option v-for="k in padCodes" :key="k" :value="k">
              {{ t('settings.padButton', { n: k }) }}
            </option>
          </select></label
        >
      </div>
    </template>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <div class="actions">
      <button>{{ t('settings.save') }}</button
      ><button type="button" class="quiet" @click="draft = copy(defaults)">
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
  margin: 2px 0;
  min-width: 0;
  background: #15151acc;
  padding: 5px 10px;
  min-height: 32px;
  box-sizing: border-box;
  font-size: 14px;
}
h3 {
  color: #ffe297;
  font-size: 16px;
  text-align: center;
  margin: 12px 0 8px;
}
.config {
  background: #201f25d9;
  box-shadow:
    0 0 0 3px #17161d,
    inset 3px 3px #ffffff42,
    inset -3px -3px #0006;
}
.config select,
.config input[type='range'] {
  width: 48%;
  padding: 4px;
}
.config input[type='checkbox'] {
  width: 20px;
  height: 20px;
  flex: none;
}
.config .actions {
  position: sticky;
  bottom: 0;
  padding: 6px 0;
  background: #201f25;
}
.config [role='alert'] {
  color: #ffb2a1;
}
@media (max-width: 650px) {
  .bindings {
    grid-template-columns: 1fr;
  }
}
</style>
