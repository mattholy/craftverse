<script setup lang="ts">
import { ref, nextTick, onMounted, watch } from 'vue'
import { applyLocale, t, type Message } from './i18n'
import WorldContent from './WorldContent.vue'
import type { World } from './worlds'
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
  initial?: 'access' | 'language'
  world?: World
  horizon?: { requested: number; actual: number; budget: number }
  actions?: PackAction[]
}>()
const categories = ['video', 'input', 'interface', 'access', 'language'] as const
const worldCategories = ['mods', 'textures'] as const
type Category = (typeof categories)[number] | (typeof worldCategories)[number]
const targetId = ref('')
const emit = defineEmits<{
  change: [settings: Settings]
  close: []
  trailChange: []
  inspect: [event: MouseEvent]
}>()
const section = ref<Category | undefined>(props.initial)
const form = ref<HTMLFormElement>()
onMounted(() => form.value?.focus())
async function show(group?: Category) {
  section.value = group
  await nextTick()
  form.value?.focus()
}
function back() {
  if (error.value === 'settings.conflict') {
    draft.value = copy(props.settings)
    error.value = undefined
  }
  if (section.value && !props.initial) void show()
  else emit('close')
}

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
watch(
  draft,
  () => {
    if (
      !valid(
        draft.value,
        props.actions?.map((a) => a.id),
      )
    ) {
      error.value = 'settings.conflict'
      return
    }
    if (draft.value.language !== props.settings.language) applyLocale(draft.value.language)
    emit('change', copy(draft.value))
    try {
      localStorage.setItem(settingsKey, JSON.stringify(draft.value))
      error.value = undefined
    } catch {
      error.value = 'settings.error'
    }
  },
  { deep: true },
)
</script>
<template>
  <form
    ref="form"
    tabindex="-1"
    class="shelf config"
    @submit.prevent="back"
    @keydown.esc.stop.prevent="back"
  >
    <h2>{{ section ? t(`settings.${section}`) : t('settings.title') }}</h2>
    <div v-if="!section" class="bindings categories">
      <button type="button" v-for="group in categories" :key="group" @click="show(group)">
        {{ t(`settings.${group}`) }}
      </button>
      <button type="button" @click="emit('inspect', $event)">{{ t('app.diagnostics') }}</button>
      <button type="button" class="reset" @click="draft = copy(defaults)">
        {{ t('settings.reset') }}
      </button>
      <h3>{{ t('settings.worldContent') }}</h3>
      <button type="button" v-for="group in worldCategories" :key="group" @click="show(group)">
        {{ t(`settings.${group}`) }}
      </button>
    </div>
    <div v-else-if="section === 'input'" class="bindings">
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
      <label v-for="k in ['sensitivity', 'deadzone'] as const" :key="k"
        >{{ t(`settings.${k}`, { value: draft[k] })
        }}<input
          v-model.number="draft[k]"
          type="range"
          :min="k === 'sensitivity' ? 25 : 0"
          :max="k === 'sensitivity' ? 250 : 80"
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
    <div v-else-if="section === 'video'" class="bindings">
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
    </div>
    <div v-else-if="section === 'access'" class="bindings">
      <label
        >{{ t('settings.scale', { value: draft.scale })
        }}<input type="range" min="75" max="150" step="25" v-model.number="draft.scale"
      /></label>
      <label>{{ t('settings.reduce') }}<input type="checkbox" v-model="draft.reduce" /></label>
      <label>{{ t('settings.cues') }}<input type="checkbox" v-model="draft.cues" /></label>
    </div>
    <div v-else-if="section === 'language'" class="bindings">
      <button
        v-for="(label, code) in { auto: 'auto', 'zh-CN': 'zh', 'en-US': 'en' } as const"
        :key="code"
        type="button"
        :aria-pressed="draft.language === code"
        @click="draft.language = code"
      >
        {{ t(`settings.${label}`) }}
      </button>
    </div>
    <div v-else-if="section === 'interface'" class="bindings">
      <label
        >{{ t('settings.volume', { value: draft.volume })
        }}<input type="range" v-model.number="draft.volume" min="0" max="100" step="5"
      /></label>
      <label
        >{{ t('settings.theme') }}
        <select v-model="draft.theme">
          <option value="default">{{ t('settings.standard') }}</option>
          <option value="pine">{{ t('settings.pine') }}</option>
        </select>
      </label>
    </div>
    <WorldContent
      v-else
      v-model="targetId"
      :section="section"
      :world="world"
      @trail-change="emit('trailChange')"
    />
    <template v-if="section === 'input' && actions?.length">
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
      <button data-back type="submit">{{ t('settings.done') }}</button>
    </div>
  </form>
</template>
<style scoped>
.bindings {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: calc(4 * var(--unit)) calc(8 * var(--unit));
  width: min(94%, calc(308 * var(--unit)));
  margin: 0 auto;
}
.categories {
  margin-top: calc(8dvh / var(--menu-scale));
}
.categories h3,
.categories .reset {
  grid-column: 1 / -1;
}
.categories .reset {
  width: var(--menu-width);
  max-width: 100%;
  justify-self: center;
}
.categories h3 {
  margin: calc(10 * var(--unit)) 0 calc(2 * var(--unit));
  font-size: calc(9 * var(--unit));
  font-weight: 400;
}
.config button[aria-pressed='true'] {
  outline: 2px solid white;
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
  display: flex;
  flex-direction: column;
  min-height: calc(100dvh / var(--menu-scale));
  outline: none;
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
  margin: auto auto 0;
  width: var(--menu-width);
  padding: 16px 0;
}
.config .actions button {
  flex: 1;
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
