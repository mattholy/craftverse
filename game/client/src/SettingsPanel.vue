<script lang="ts">
import { t, type Message } from './i18n'

type HorizonInfo = { requested: number; actual: number; budget: number; state: Message }

function budgetLabel(kib: number) {
  return kib >= 1024 ? t('settings.mib', { value: kib / 1024 }) : t('settings.kib', { value: kib })
}

export function horizonLabel(info: HorizonInfo) {
  return t('settings.range', { ...info, budget: budgetLabel(info.budget) })
}

// Sampling can reach 100% before the renderer publishes a generation.
// Keep the last visible range separate from the state of the pending mesh.
export function horizonStatus(range: Uint32Array) {
  const requested = range[0]!
  const active = range[1]!
  if (!requested) return 'settings.horizonOff'
  if (range[4]) return active ? 'settings.horizonRefining' : 'settings.horizonPreparing'
  if (!active) return 'settings.horizonNearOnly'
  const reduced = range[5]! < 4
  if (active < requested) return reduced ? 'settings.horizonLimited' : 'settings.horizonShort'
  return reduced ? 'settings.horizonReduced' : 'settings.horizonReady'
}
</script>

<script setup lang="ts">
import { computed, ref, nextTick, onMounted, watch } from 'vue'
import { applyLocale } from './i18n'
import WorldContent from './WorldContent.vue'
import type { World } from './worlds'
import type { PackAction } from './packActions'
import {
  distances,
  budgets,
  defaults,
  controls,
  padCodes,
  activeVideo,
  qualities,
  resolutions,
  type Quality,
  type Video,
  settingsKey,
  valid,
  type Settings,
} from './settings'
const props = defineProps<{
  settings: Settings
  initial?: 'access' | 'language'
  world?: World
  horizon?: HorizonInfo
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
const video = computed(() => activeVideo(draft.value))
function chooseQuality(quality: Quality) {
  if (quality === 'custom') draft.value.customVideo ??= { ...video.value }
  draft.value.quality = quality
}
function adjust(key: keyof Video, event: Event) {
  draft.value.customVideo = {
    ...video.value,
    [key]: Number((event.target as HTMLSelectElement).value),
  }
  draft.value.quality = 'custom'
}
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
    <div v-else-if="section === 'video'" class="bindings video">
      <h3 id="quality">{{ t('settings.quality') }}</h3>
      <div class="presets" role="group" aria-labelledby="quality">
        <button
          type="button"
          v-for="quality in qualities"
          :key="quality"
          :data-quality="quality"
          :aria-pressed="draft.quality === quality"
          @click="chooseQuality(quality)"
        >
          {{ t(`settings.${quality}`) }}
        </button>
      </div>
      <label>
        {{ t('settings.resolutionCap') }}
        <select :value="video.height" @change="adjust('height', $event)">
          <option v-for="height in resolutions" :key="height" :value="height">
            {{
              t('settings.dimensions', { width: String((height * 16) / 9), height: String(height) })
            }}
          </option>
        </select>
      </label>
      <label
        >{{ t('settings.distance') }}
        <select :value="video.distance" @change="adjust('distance', $event)">
          <option v-for="d in distances" :key="d" :value="d">
            {{
              d
                ? t(d === 4096 ? 'settings.tier4096' : 'settings.km', { km: (d * 16) / 1000 })
                : t('settings.tier0')
            }}
          </option>
        </select>
      </label>
      <label
        >{{ t('settings.budget')
        }}<select :value="video.budget" @change="adjust('budget', $event)">
          <option v-for="b in budgets" :key="b" :value="b">
            {{ budgetLabel(b) }}
          </option>
        </select></label
      >
      <label>{{ t('settings.fps') }}<input type="checkbox" v-model="draft.fps" /></label>
      <output v-if="horizon">{{ horizonLabel(horizon) }}</output>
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
.video {
  margin-top: calc(6dvh / var(--menu-scale));
}
.video h3,
.presets,
.video output {
  grid-column: 1 / -1;
}
.presets {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: calc(5 * var(--unit));
}
.presets button {
  min-width: 0;
  padding-inline: 4px;
  font-weight: 700;
}
.presets button[aria-pressed='true'] {
  color: #ffecac;
  outline-color: #ffdc66;
}
.presets button:focus-visible {
  outline: 3px solid white;
  outline-offset: 2px;
}
.video output {
  font-size: 14px;
  line-height: 1.5;
  padding: 6px;
}
.video label {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 4px;
  text-align: start;
}
.video select {
  flex-shrink: 0;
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
  .presets {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .presets button:last-child {
    grid-column: 1 / -1;
  }
  .bindings {
    grid-template-columns: 1fr;
  }
}
</style>
