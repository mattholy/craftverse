<script setup lang="ts">
import { computed, ref, shallowRef, onMounted } from 'vue'
import GameDialog from './GameDialog.vue'
import { i18n, t, failure, type Message } from './i18n'
import { rescue } from './transfer'
import { spaceError } from './quota'
import { history, rollback, type Revision } from './storage'
import { copyToSite, pick, reselect, occupy, readWorld, type World } from './worlds'
const props = defineProps<{ world: World }>()
const emit = defineEmits<{ close: [] }>()
const points = shallowRef<Awaited<ReturnType<typeof history>>>([])
const currentTime = ref(0)
const date = computed(
  () =>
    new Intl.DateTimeFormat(i18n.global.locale.value, { dateStyle: 'medium', timeStyle: 'medium' }),
)
const head = shallowRef<Revision>()
const error = ref<Message>()
let source: FileSystemDirectoryHandle
const progress = ref(0)
const controller = shallowRef<AbortController>()
async function download() {
  const job = new AbortController()
  controller.value = job
  progress.value = 0
  try {
    await rescue(source, props.world, head.value!, job.signal, (n) => (progress.value = n))
  } finally {
    controller.value = undefined
  }
}
const busy = ref(false)
async function run(operation: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = undefined
  try {
    await operation()
  } catch (e) {
    if (!(e instanceof DOMException && e.name === 'AbortError'))
      error.value = failure(spaceError(e) ? 'cv:quota' : e)
  } finally {
    busy.value = false
  }
}
async function refresh() {
  const { dir, save, savedAt } = await readWorld(props.world)
  currentTime.value = savedAt
  source = dir
  head.value = save
  if (!props.world.folder) points.value = await history(dir, props.world, save)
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
  await copyToSite(props.world)
  emit('close')
}
async function authorize() {
  await reselect(props.world)
  emit('close')
}
onMounted(() => run(refresh))
</script>
<template>
  <GameDialog :title="world.name" :busy="busy" @close="emit('close')">
    <div class="world-tools">
      <p v-if="world.folder">{{ t('menu.risk') }}</p>
      <template v-if="head">
        <div class="revision current">
          <time :datetime="new Date(currentTime).toISOString()">{{
            date.format(currentTime)
          }}</time>
          <span>{{ t('menu.revision', { n: head.revision }) }}</span>
        </div>
        <div class="revision" v-for="{ save, savedAt, approximate } in points" :key="save.revision">
          <time :datetime="new Date(savedAt).toISOString()">{{
            approximate
              ? t('menu.approximate', { date: date.format(savedAt) })
              : date.format(savedAt)
          }}</time>
          <button :disabled="busy" @click="run(() => recover(save.revision))">
            {{ t('menu.restore', { n: save.revision }) }}
          </button>
        </div>
        <button v-if="world.folder" :disabled="busy" @click="run(move)">
          {{ t('menu.toSite') }}
        </button>
      </template>
      <button v-if="world.folder && pick" :disabled="busy" @click="run(authorize)">
        {{ t('menu.reselect') }}
      </button>
      <button v-if="head" class="export" :disabled="busy" @click="run(download)">
        {{ t('menu.export') }}
      </button>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <template v-if="controller && head">
        <progress
          :aria-label="t('menu.export')"
          :value="progress"
          :max="1 + Object.keys(head.records).length"
        ></progress>
        <button @click="controller.abort()">{{ t('menu.cancel') }}</button>
      </template>
    </div>
  </GameDialog>
</template>
<style scoped>
.world-tools {
  display: grid;
  gap: calc(5 * var(--unit));
  text-align: center;
}
.world-tools .revision {
  display: grid;
  grid-template-columns: 1.35fr 1fr;
  align-items: center;
  gap: calc(4 * var(--unit));
}
.world-tools .current {
  color: #ffe297;
  padding-bottom: calc(4 * var(--unit));
  border-bottom: 2px solid #ffffff30;
}
.world-tools time {
  text-align: start;
  font-size: 0.88em;
  font-variant-numeric: tabular-nums;
}
.world-tools button {
  font: inherit;
  width: 100%;
  padding: calc(3 * var(--unit)) 0;
  min-width: 0;
}
.world-tools .export {
  margin-top: calc(4 * var(--unit));
}
.world-tools progress {
  width: 100%;
}
@media (max-width: 480px) {
  .world-tools .revision {
    grid-template-columns: 1fr;
  }
  .world-tools time {
    text-align: center;
  }
}
</style>
