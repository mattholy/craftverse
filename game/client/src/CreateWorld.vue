<script setup lang="ts">
import { computed, ref } from 'vue'
import { t, type Message } from './i18n'
import { availableName, worldSeed } from './world-input'
import { create, type World } from './worlds'

const props = defineProps<{ worlds: World[]; checking: boolean; missing: boolean }>()
const emit = defineEmits<{ close: []; created: [world: World] }>()
const name = ref(t('menu.default'))
const seed = ref('')
const mode = ref<World['mode']>('creative')
const night = ref(false)
const busy = ref(false)
const error = ref<Message['key']>()
const title = computed(() => name.value.trim())
const preview = computed(() => availableName(title.value, props.worlds))
const resolvedSeed = computed(() => worldSeed(seed.value))

async function submit() {
  if (busy.value || resolvedSeed.value === undefined) return
  if (!title.value) {
    error.value = 'menu.invalid'
    return
  }
  busy.value = true
  error.value = undefined
  try {
    const world: World = {
      id: crypto.randomUUID(),
      name: title.value,
      seed: resolvedSeed.value,
      mode: mode.value,
      night: night.value,
    }
    emit('created', await create(world))
  } catch (e) {
    if (!(e instanceof DOMException && e.name === 'AbortError')) error.value = 'menu.writeError'
    busy.value = false
  }
}
</script>
<template>
  <form
    class="shelf browser-menu new-world"
    @submit.prevent="submit"
    @keydown.esc.stop="!busy && emit('close')"
  >
    <h2>{{ t('menu.new') }}</h2>
    <div class="entries">
      <fieldset :disabled="busy">
        <label
          >{{ t('menu.name') }}
          <input v-model="name" maxlength="48" @input="error = undefined" />
        </label>
        <small v-if="preview !== title">{{ t('menu.saveAs', { name: preview }) }}</small>
        <label
          >{{ t('menu.mode') }}
          <select v-model="mode">
            <option value="creative">{{ t('menu.creative') }}</option>
            <option value="survival">{{ t('menu.survival') }}</option>
          </select>
        </label>
        <label
          >{{ t('menu.seed') }}
          <input
            v-model="seed"
            :placeholder="t('menu.seedHint')"
            :aria-invalid="resolvedSeed === undefined"
            spellcheck="false"
          />
        </label>
        <small v-if="resolvedSeed === undefined" role="alert">{{ t('menu.seedLength') }}</small>
        <small v-else-if="seed && resolvedSeed !== seed">{{
          t('menu.seedValue', { seed: resolvedSeed })
        }}</small>
        <label class="toggle"><input type="checkbox" v-model="night" />{{ t('menu.night') }}</label>
        <small v-if="checking">{{ t('diagnostics.checking') }}</small>
        <small v-else-if="missing">{{ t('menu.storageOnly') }}</small>
      </fieldset>
    </div>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <div class="menu-buttons">
      <div>
        <button class="positive" :disabled="busy || resolvedSeed === undefined">
          {{ t('menu.create') }}
        </button>
        <button type="button" data-back class="quiet" :disabled="busy" @click="emit('close')">
          {{ t('menu.cancel') }}
        </button>
      </div>
    </div>
  </form>
</template>
<style>
.new-world fieldset {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: calc(8 * var(--unit));
  text-align: left;
  font-size: calc(9 * var(--unit));
  margin: calc(12 * var(--unit)) 0;
}
.new-world fieldset label {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: calc(3 * var(--unit));
  margin: 0;
}
.new-world fieldset label.toggle {
  grid-template-columns: auto 1fr;
  cursor: pointer;
}
.new-world fieldset input:not([type='checkbox']),
.new-world fieldset select {
  width: 100%;
  min-height: calc(20 * var(--unit));
}
.new-world fieldset small {
  margin: calc(-5 * var(--unit)) 0 0;
  overflow-wrap: anywhere;
}
.shelf.new-world [role='alert'] {
  color: #ffaaa0;
}
.new-world input::placeholder {
  color: #aaa;
}
</style>
