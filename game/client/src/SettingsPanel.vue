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
import { applyLocale, keyName } from './i18n'
import InputGlyph from './InputGlyph.vue'
import { usePadIcons } from './padIcons'
import PackManager from './PackManager.vue'
import WorldContent from './WorldContent.vue'
import type { Entry } from './ui/packs'
import type { PackAction } from './packActions'
import {
  distances,
  budgets,
  defaults,
  controls,
  modifiers,
  padCodes,
  padFamilies,
  padActions,
  padChoices,
  optionalPad,
  physicalButton,
  padDefaults,
  type PadAction,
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
  horizon?: HorizonInfo
  actions?: PackAction[]
  content?: { world: string; entries?: Entry[] }
}>()
const categories = ['video', 'input', 'interface', 'access', 'language'] as const
const packCategories = ['mods', 'textures'] as const
type Category = (typeof categories)[number] | (typeof packCategories)[number]
const emit = defineEmits<{
  change: [settings: Settings]
  close: []
  inspect: [event: MouseEvent]
}>()
const section = ref<Category | undefined>(props.initial)
const form = ref<HTMLFormElement>()
onMounted(() => form.value?.focus())
async function show(group?: Category) {
  const previous = section.value
  section.value = group
  await nextTick()
  const opener =
    !group && form.value?.querySelector<HTMLButtonElement>(`[data-category="${previous}"]`)
  if (opener) opener.focus()
  else form.value?.focus()
}
function escape(event: KeyboardEvent) {
  // The first Escape belongs to the open select, even when an option has focus.
  if (form.value?.querySelector('select:open')) return
  event.preventDefault()
  back()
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
  return { ...settings, padBindings: { ...settings.padBindings }, bindings }
}
const draft = ref(copy(props.settings))
const { detected, family, padNames, padName } = usePadIcons(() => draft.value)
function rebind(action: PadAction, event: Event) {
  const bindings = draft.value.padBindings
  const code = Number((event.target as HTMLSelectElement).value)
  const other = padActions.find((a) => bindings[a] === code)
  if (other && code !== -1) {
    if (bindings[action] === -1 && !optionalPad.has(other)) return
    bindings[other] = bindings[action]
  }
  bindings[action] = code
}
function resetPad() {
  draft.value.padBindings = { ...padDefaults }
  draft.value.swap = defaults.swap
  draft.value.confirm = defaults.confirm
}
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
    aria-labelledby="settings-title"
    @submit.prevent="back"
    @keydown.esc.stop="escape"
  >
    <h2 id="settings-title">{{ section ? t(`settings.${section}`) : t('settings.title') }}</h2>
    <div class="entries" :key="section === 'mods' || section === 'textures' ? 'packs' : section">
      <div v-if="!section" class="bindings categories">
        <h3>{{ t('settings.device') }}</h3>
        <button
          type="button"
          v-for="group in categories"
          :key="group"
          :data-category="group"
          @click="show(group)"
        >
          {{ t(`settings.${group}`) }}
        </button>
        <button type="button" @click="emit('inspect', $event)">{{ t('app.diagnostics') }}</button>
        <h3>{{ t(content ? 'online.activePacks' : 'settings.management') }}</h3>
        <button
          type="button"
          v-for="group in packCategories"
          :key="group"
          :data-category="group"
          @click="show(group)"
        >
          {{ t(`settings.${group}`) }}
        </button>
      </div>
      <div v-else-if="section === 'input'" class="bindings">
        <label class="slider">
          <span>{{ t('settings.sensitivity', { value: draft.sensitivity }) }}</span>
          <input v-model.number="draft.sensitivity" type="range" min="25" max="250" step="5" />
        </label>
        <label>{{ t('settings.invert') }}<input v-model="draft.invert" type="checkbox" /></label>
        <h3>{{ t('settings.control') }}</h3>
        <label v-for="k in controls" :key="k"
          >{{ t(`settings.${k}`) }}<InputGlyph aria-hidden="true" :name="keyName(draft[k])" />
          <select class="icon-select" v-model="draft[k]">
            <option
              v-for="key in k === 'jump'
                ? ['Space', ...keys]
                : k === 'sprint' || k === 'crouch'
                  ? [...modifiers, ...keys]
                  : keys"
              :key="key"
              :value="key"
            >
              {{ keyName(key) }}
            </option>
          </select></label
        >
        <label class="wide"
          >{{ t('settings.mouse')
          }}<span class="mouse-pair" aria-hidden="true"
            ><InputGlyph :name="draft.mouse ? 'Mouse2' : 'Mouse0'" /><InputGlyph
              :name="draft.mouse ? 'Mouse0' : 'Mouse2'" /></span
          ><input v-model="draft.mouse" type="checkbox"
        /></label>
        <h3>{{ t('settings.controller') }}</h3>
        <label class="wide"
          >{{ t('settings.padStyle') }}
          <select v-model="draft.padStyle">
            <option value="auto">
              {{ t('settings.autoPad', { family: t(`settings.${detected ?? 'xbox'}`) }) }}
            </option>
            <option v-for="style in padFamilies" :key="style" :value="style">
              {{ t(`settings.${style}`) }}
            </option>
          </select>
        </label>
        <label class="slider">
          <span>{{ t('settings.deadzone', { value: draft.deadzone }) }}</span>
          <input v-model.number="draft.deadzone" type="range" min="0" max="80" step="5" />
        </label>
        <label
          >{{ t('settings.curve')
          }}<select v-model="draft.curve">
            <option :value="1">{{ t('settings.linear') }}</option>
            <option :value="2">{{ t('settings.quadratic') }}</option>
          </select></label
        >
        <label
          >{{ t('settings.confirm')
          }}<InputGlyph aria-hidden="true" :pad="family" :name="padNames[draft.confirm]!" />
          <select class="icon-select" v-model="draft.confirm">
            <option :value="0">{{ t('settings.south', { key: padNames[0]! }) }}</option>
            <option :value="1">{{ t('settings.east', { key: padNames[1]! }) }}</option>
          </select></label
        >
        <label>{{ t('settings.swap') }}<input v-model="draft.swap" type="checkbox" /></label>
        <label v-for="action in padActions" :key="action">
          {{ t(`padActions.${action}`) }}
          <InputGlyph
            v-if="draft.padBindings[action] >= 0"
            aria-hidden="true"
            :pad="family"
            :name="padName(action)"
          />
          <select
            :class="{ 'icon-select': draft.padBindings[action] >= 0 }"
            :value="draft.padBindings[action]"
            @change="rebind(action, $event)"
          >
            <option v-if="optionalPad.has(action)" :value="-1">{{ t('settings.unbound') }}</option>
            <option
              v-for="code in padChoices"
              :key="code"
              :value="code"
              :disabled="
                draft.padBindings[action] === -1 &&
                padActions.some((a) => !optionalPad.has(a) && draft.padBindings[a] === code)
              "
            >
              {{ padNames[physicalButton(draft, code)] }}
            </option>
          </select>
        </label>
        <small class="wide">{{ t('settings.doubleJump', { key: padName('jump') }) }}</small>
        <button class="wide" type="button" @click="resetPad">{{ t('settings.resetPad') }}</button>
        <template v-if="actions?.length">
          <h3>{{ t('settings.bindings') }}</h3>
          <template v-for="a in actions" :key="a.id">
            <label
              >{{ a.label() }} · {{ t('settings.control')
              }}<InputGlyph
                v-if="draft.bindings[a.id]!.key"
                aria-hidden="true"
                :name="keyName(draft.bindings[a.id]!.key)"
              /><select
                :class="{ 'icon-select': draft.bindings[a.id]!.key }"
                v-model="draft.bindings[a.id]!.key"
              >
                <option value="">{{ t('settings.unbound') }}</option>
                <option value="Mouse1">{{ t('settings.mouseMid') }}</option>
                <option v-for="k in keys.slice(0, 26)" :key="k" :value="k">{{ k.slice(3) }}</option>
              </select></label
            >
            <label
              >{{ a.label() }} · {{ t('settings.controller')
              }}<InputGlyph
                v-if="draft.bindings[a.id]!.pad"
                aria-hidden="true"
                :pad="family"
                :name="padNames[Number(draft.bindings[a.id]!.pad)]!"
              /><select
                :class="{ 'icon-select': draft.bindings[a.id]!.pad }"
                v-model="draft.bindings[a.id]!.pad"
              >
                <option value="">{{ t('settings.unbound') }}</option>
                <option v-for="k in padCodes" :key="k" :value="k">
                  {{ padNames[Number(k)] }}
                </option>
              </select></label
            >
          </template>
        </template>
        <slot name="help" />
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
                t('settings.dimensions', {
                  width: String((height * 16) / 9),
                  height: String(height),
                })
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
        <label class="slider wide">
          <span>{{ t('settings.scale', { value: draft.scale }) }}</span>
          <input type="range" min="75" max="150" step="25" v-model.number="draft.scale"
        /></label>
        <label>{{ t('settings.reduce') }}<input type="checkbox" v-model="draft.reduce" /></label>
        <label>{{ t('settings.cues') }}<input type="checkbox" v-model="draft.cues" /></label>
      </div>
      <div v-else-if="section === 'language'" class="bindings single">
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
      <div v-else-if="section === 'interface'" class="bindings single">
        <label class="slider wide">
          <span>{{ t('settings.volume', { value: draft.volume }) }}</span>
          <input type="range" v-model.number="draft.volume" min="0" max="100" step="5"
        /></label>
        <label>{{ t('settings.guide') }}<input type="checkbox" v-model="draft.guide" /></label>
        <label
          >{{ t('settings.theme') }}
          <select v-model="draft.theme" :disabled="!!content">
            <option value="default">{{ t('settings.standard') }}</option>
            <option value="pine">{{ t('settings.pine') }}</option>
          </select>
        </label>
      </div>
      <WorldContent v-else-if="content" v-bind="content" :kind="section" />
      <PackManager v-else :kind="section" @select="show" />
    </div>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <div class="actions">
      <button
        v-if="!section"
        type="button"
        class="reset"
        @click="draft = copy(content ? { ...defaults, theme: draft.theme } : defaults)"
      >
        {{ t('settings.reset') }}
      </button>
      <button data-back type="submit">{{ t('settings.done') }}</button>
    </div>
  </form>
</template>
<style>
/* Both entry points share the same menu surface and controls. */
.shelf.config {
  --row: calc(20 * var(--unit));
  display: flex;
  flex-direction: column;
  align-items: center;
  height: calc(100dvh / var(--menu-scale));
  font-size: calc(9 * var(--unit));
  line-height: 1.25;
  text-shadow: 2px 2px #141425;
  outline: none;
}
.config .entries {
  container-type: inline-size;
  scroll-padding: calc(6 * var(--unit));
}
.config .entries:has(.pack-manager) {
  padding: 0;
}
.config .bindings,
.config .actions {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: calc(4 * var(--unit)) calc(8 * var(--unit));
  width: min(94%, calc(308 * var(--unit)));
  margin: auto 0;
}
.config .single,
.config .actions:has(> :only-child) {
  width: var(--menu-width);
  grid-template-columns: minmax(0, 1fr);
}
.config .actions {
  margin: calc(7 * var(--unit)) 0;
}
.config :is(h3, .wide, .presets, output) {
  grid-column: 1 / -1;
}
.config h3 {
  display: flex;
  align-items: center;
  gap: calc(6 * var(--unit));
  margin: calc(6 * var(--unit)) 0 calc(2 * var(--unit));
  color: #ffe297;
  font: inherit;
}
.config h3:first-child {
  margin-top: 0;
}
.config h3::before,
.config h3::after {
  content: '';
  flex: 1;
  border-top: 2px solid #ffffff65;
  box-shadow: 0 2px #0007;
}
.config .presets {
  display: grid;
  grid-template-columns: repeat(5, minmax(0, 1fr));
  gap: calc(4 * var(--unit));
  margin-bottom: calc(3 * var(--unit));
}
.config button[aria-pressed='true'] {
  outline: 2px solid #ffdc66;
  color: #ffecac;
}
.config button:focus-visible {
  outline: 3px solid white;
  outline-offset: 2px;
}
.config .bindings label {
  position: relative;
  margin: 0;
  min-width: 0;
  box-sizing: border-box;
  min-height: var(--row);
  padding: 4px calc(6 * var(--unit));
  gap: calc(4 * var(--unit));
  text-align: start;
  font: inherit;
  overflow-wrap: anywhere;
}
.client .shelf.config select {
  width: auto;
  max-width: 60%;
  padding: 0;
  background: none;
  border: none;
  border-image: none;
  text-align: end;
  text-overflow: ellipsis;
  color: #fff1b8;
  text-shadow: inherit;
}
.bindings label > :is(kbd, svg, .mouse-pair) {
  margin-left: auto;
  pointer-events: none;
  font-size: 0.87em;
  flex-shrink: 0;
}
.mouse-pair {
  display: flex;
  gap: 0.35em;
}
.client .shelf.config select.icon-select {
  position: absolute;
  inset: 0;
  width: 100%;
  max-width: none;
  height: 100%;
  padding: 0 calc(6 * var(--unit));
  white-space: nowrap;
  color: transparent;
  text-shadow: none;
}
.config label:has(.icon-select) {
  padding-right: calc(14 * var(--unit));
}
.config label:has(.icon-select:focus-visible) {
  outline: 2px solid white;
}
/* Let the whole stone row open Chromium's native picker. */
.config select::before {
  content: '';
  position: absolute;
  inset: 0;
}
.client .shelf.config input[type='checkbox'] {
  width: calc(12 * var(--unit));
  height: calc(12 * var(--unit));
}
.config .bindings .slider {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  padding: 0;
  text-align: center;
}
.config .slider > * {
  grid-area: 1 / 1;
}
.config .slider span {
  z-index: 1;
  pointer-events: none;
  text-shadow:
    1px 2px #111,
    -1px -1px #111;
}
.client .shelf.config input[type='range'] {
  margin: 0;
  width: 100%;
  height: var(--row);
}
.client .shelf.config input[type='range']::-webkit-slider-thumb {
  height: var(--row);
  width: calc(8 * var(--unit));
}
.config output {
  margin: calc(3 * var(--unit)) 0;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.config [role='alert'] {
  color: #ffb2a1;
  max-width: 94%;
  margin: 0;
}
@container (width < 36em) {
  .config .bindings {
    grid-template-columns: minmax(0, 1fr);
  }
  .config .presets {
    grid-template-columns: repeat(2, minmax(0, 1fr));
  }
  .config .presets button:last-child {
    grid-column: 1 / -1;
  }
}
</style>
