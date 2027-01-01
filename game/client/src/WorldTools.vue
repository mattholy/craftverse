<script setup lang="ts">
import { computed, ref, shallowRef, onMounted } from 'vue'
import GameDialog from './GameDialog.vue'
import { i18n, t, failure, type Message } from './i18n'
import { rescue } from './transfer'
import { spaceError } from './quota'
import { history, rollback, type Revision } from './storage'
import { occupy, readWorld, type World } from './worlds'
import { changeMode } from './worldEditor'
const props = defineProps<{ world: World }>()
const emit = defineEmits<{ close: []; configure: [revision: number] }>()
const points = shallowRef<Awaited<ReturnType<typeof history>>>([])
const currentTime = ref(0)
const target = shallowRef<(typeof points.value)[number]>()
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
  points.value = await history(dir, props.world, save)
}
async function recover(n: number) {
  target.value = undefined
  const lease = new AbortController()
  try {
    await occupy(props.world, lease.signal)
    const { dir, save } = await readWorld(props.world)
    if (save.revision !== head.value?.revision) throw new Error('cv:worldRead')
    await rollback(dir, props.world, n, (original, old) =>
      changeMode(dir, original, props.world, old),
    )
    await refresh()
  } finally {
    lease.abort()
  }
}
onMounted(() => run(refresh))
</script>
<template>
  <GameDialog :title="world.name" :busy="busy" @close="emit('close')">
    <div class="world-tools">
      <template v-if="head">
        <div class="revision current">
          <time :datetime="new Date(currentTime).toISOString()">{{
            date.format(currentTime)
          }}</time>
          <span>{{ t('menu.currentSave') }}</span>
        </div>
        <h3>{{ t('menu.snapshots') }}</h3>
        <small v-if="!points.length">{{ t('menu.emptySnapshots') }}</small>
        <div class="revision" v-for="point in points" :key="point.save.revision">
          <time :datetime="new Date(point.savedAt).toISOString()">{{
            point.approximate
              ? t('menu.approximate', { date: date.format(point.savedAt) })
              : date.format(point.savedAt)
          }}</time>
          <button :disabled="busy" @click="target = point">
            {{ t('menu.restore') }}
          </button>
        </div>
      </template>
      <div v-if="head" class="tool-buttons">
        <button :disabled="busy" @click="run(download)">{{ t('menu.export') }}</button>
        <button :disabled="busy" @click="emit('configure', head.revision)">
          {{ t('worldEditor.title') }}
        </button>
      </div>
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
  <GameDialog
    v-if="target"
    :title="t('menu.restore')"
    :message="t('menu.restoreNote', { date: date.format(target.savedAt) })"
    :confirm="t('menu.restore')"
    negative
    @close="target = undefined"
    @confirm="run(() => recover(target!.save.revision))"
  />
</template>
<style scoped>
.world-tools h3 {
  font: inherit;
  margin: 0;
  color: #ffe297;
}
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
.world-tools .tool-buttons {
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: calc(4 * var(--unit));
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
