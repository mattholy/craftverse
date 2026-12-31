<script setup lang="ts">
import { ref } from 'vue'
import { t, type Message } from './i18n'
import { create, pick, validSeed, type World } from './worlds'
const emit = defineEmits<{ close: [created: boolean] }>()
const name = ref(t('menu.default'))
const seed = ref('')
const mode = ref<World['mode']>('creative')
const local = ref(true)
const peak = ref(false)
const night = ref(false)
const busy = ref(false)
const error = ref<Message['key']>()
async function submit() {
  if (busy.value) return
  const title = name.value.trim()
  if (!title || (seed.value && !validSeed(seed.value))) {
    error.value = 'menu.invalid'
    return
  }
  busy.value = true
  error.value = undefined
  try {
    const world: World = {
      id: crypto.randomUUID(),
      name: title,
      seed: seed.value || String(crypto.getRandomValues(new BigUint64Array(1))[0]),
      mode: mode.value,
      night: night.value,
      peak: peak.value || undefined,
    }
    if (!local.value) world.folder = await pick!({ mode: 'readwrite' })
    await create(world)
    emit('close', true)
  } catch (e) {
    if (e instanceof DOMException && e.name === 'AbortError') return
    error.value =
      e instanceof DOMException && e.name === 'ConstraintError'
        ? 'menu.duplicate'
        : 'menu.writeError'
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <form class="shelf" @submit.prevent="submit" @keydown.esc.stop="!busy && emit('close', false)">
    <h2>{{ t('menu.new') }}</h2>
    <fieldset :disabled="busy">
      <label>{{ t('menu.name') }}<input v-model="name" maxlength="48" /></label>
      <label
        >{{ t('menu.seed')
        }}<input
          v-model.trim="seed"
          inputmode="numeric"
          maxlength="20"
          :placeholder="t('menu.auto')"
      /></label>
      <label
        >{{ t('menu.mode')
        }}<select v-model="mode">
          <option value="creative">{{ t('menu.creative') }}</option>
          <option value="survival">{{ t('menu.survival') }}</option>
        </select></label
      >
      <label
        >{{ t('menu.storage')
        }}<select v-model="local">
          <option :value="true">{{ t('menu.site') }}</option>
          <option :value="false" :disabled="!pick">{{ t('menu.folder') }}</option>
        </select></label
      >
      <small v-if="!local">{{ t('menu.risk') }}</small>
      <label>{{ t('play.peak') }}<input type="checkbox" v-model="peak" /></label>
      <label>{{ t('menu.night') }}<input type="checkbox" v-model="night" /></label>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <div class="actions">
        <button>{{ t('menu.create') }}</button
        ><button type="button" data-back class="quiet" @click="emit('close', false)">
          {{ t('menu.cancel') }}
        </button>
      </div>
    </fieldset>
  </form>
</template>
