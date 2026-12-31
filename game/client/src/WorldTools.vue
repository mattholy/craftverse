<script setup lang="ts">
import { ref, shallowRef, onMounted } from 'vue'
import { t, failure, type Message } from './i18n'
import { history, rollback, type Revision } from './storage'
import { relocate, pick, reselect, occupy, readWorld, type World } from './worlds'
const props = defineProps<{ world: World }>()
const emit = defineEmits<{ close: [] }>()
const points = shallowRef<Revision[]>([])
const head = shallowRef<Revision>()
const error = ref<Message>()
const busy = ref(false)
async function run(operation: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = undefined
  try {
    await operation()
  } catch (e) {
    if (!(e instanceof DOMException && e.name === 'AbortError')) error.value = failure(e)
  } finally {
    busy.value = false
  }
}
async function refresh() {
  const { dir, save } = await readWorld(props.world)
  head.value = save
  points.value = await history(dir, props.world, save)
}
async function recover(n: number) {
  const lease = new AbortController()
  try {
    await occupy(props.world, lease.signal)
    const { dir } = await readWorld(props.world)
    await rollback(dir, props.world, n)
    await refresh()
  } finally {
    lease.abort()
  }
}
async function move() {
  await relocate(props.world)
  emit('close')
}
async function authorize() {
  await reselect(props.world)
  emit('close')
}
onMounted(() => run(refresh))
</script>
<template>
  <div class="shelf">
    <h2>{{ world.name }}</h2>
    <p v-if="world.folder">{{ t('menu.risk') }}</p>
    <fieldset :disabled="busy">
      <p v-if="head">{{ t('menu.revision', { n: head.revision }) }}</p>
      <div class="actions" v-if="!world.folder && points.length">
        <button
          class="quiet"
          v-for="p in points"
          :key="p.revision"
          @click="run(() => recover(p.revision))"
        >
          {{ t('menu.restore', { n: p.revision }) }}
        </button>
      </div>
      <button v-if="head && (world.folder || pick)" class="quiet" @click="run(move)">
        {{ t(world.folder ? 'menu.toSite' : 'menu.toFolder') }}
      </button>
      <button v-if="world.folder && pick" class="quiet" @click="run(authorize)">
        {{ t('menu.reselect') }}
      </button>
      <p role="alert" v-if="error">{{ t(error) }}</p>
      <div class="actions">
        <button data-back @click="emit('close')">{{ t('app.back') }}</button>
      </div>
    </fieldset>
  </div>
</template>
