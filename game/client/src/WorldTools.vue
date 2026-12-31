<script setup lang="ts">
import { computed, ref, shallowRef, onMounted } from 'vue'
import { t, failure, type Message } from './i18n'
import { rescue, contents, references, type Dependency } from './transfer'
import { spaceError } from './quota'
import { history, rollback, type Revision } from './storage'
import { removeWorld, relocate, pick, reselect, occupy, readWorld, type World } from './worlds'
const props = defineProps<{ world: World }>()
const emit = defineEmits<{ close: [warning?: Message['key']] }>()
const points = shallowRef<Revision[]>([])
const head = shallowRef<Revision>()
const error = ref<Message>()
let source: FileSystemDirectoryHandle
const migration = ref(false)
const packages = shallowRef<Dependency[]>([])
const mode = computed(() => (migration.value ? 'migration' : 'share'))
const keys = computed(() =>
  head.value ? Object.keys(contents(head.value, mode.value).records) : [],
)
const regions = computed(() => keys.value.filter((k) => k.startsWith('surface/')).length)
const players = computed(() => keys.value.filter((k) => k.startsWith('player/')).length)
const progress = ref(0)
const controller = shallowRef<AbortController>()
async function download() {
  const job = new AbortController()
  controller.value = job
  progress.value = 0
  try {
    await rescue(
      source,
      props.world,
      head.value!,
      job.signal,
      (n) => (progress.value = n),
      mode.value,
    )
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
  const { dir, save } = await readWorld(props.world)
  source = dir
  head.value = save
  points.value = await history(dir, props.world, save)
  packages.value = await references(dir, props.world, save)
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
const confirmation = ref<HTMLDialogElement>()
async function remove() {
  try {
    const result = await removeWorld(props.world, head.value?.revision)
    emit('close', result === 'incomplete' ? 'menu.cleanup' : undefined)
  } finally {
    confirmation.value?.close()
  }
}
onMounted(() => run(refresh))
</script>
<template>
  <div class="shelf" @keydown.esc="!busy && emit('close')">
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
      <template v-if="head">
        <label>{{ t('menu.migrate') }}<input type="checkbox" v-model="migration" /></label>
        <small>{{ t(migration ? 'menu.private' : 'menu.public') }}</small>
        <p>{{ t('menu.preview', { regions, players, count: packages.length }) }}</p>
        <small v-for="pack of packages" :key="pack.namespace"
          >{{ pack.namespace }} · {{ pack.version }} · {{ pack.source }}</small
        >
      </template>
      <button class="quiet" v-if="head" @click="run(download)">{{ t('menu.export') }}</button>
      <p role="alert" v-if="error">{{ t(error) }}</p>
      <div class="actions">
        <button data-back @click="emit('close')">{{ t('app.back') }}</button>
        <button v-if="world.folder || head" class="quiet danger" @click="confirmation?.showModal()">
          {{ t(world.folder ? 'menu.detach' : 'menu.delete') }}
        </button>
      </div>
    </fieldset>
    <div class="actions" v-if="controller && head">
      <progress :aria-label="t('menu.export')" :value="progress" :max="1 + keys.length"></progress>
      <button @click="controller.abort()">{{ t('menu.cancel') }}</button>
    </div>
    <dialog
      ref="confirmation"
      aria-labelledby="remove-title"
      aria-describedby="remove-note"
      @keydown.esc.stop
      @cancel.prevent="!busy && confirmation?.close()"
    >
      <h2 id="remove-title">{{ t(world.folder ? 'menu.detach' : 'menu.delete') }}</h2>
      <p id="remove-note">
        {{ t(world.folder ? 'menu.detachNote' : 'menu.deleteNote', { name: world.name }) }}
      </p>
      <div class="actions">
        <button autofocus data-back :disabled="busy" @click="confirmation?.close()">
          {{ t('menu.cancel') }}
        </button>
        <button class="danger" :disabled="busy" @click="run(remove)">
          {{ t(world.folder ? 'menu.confirmDetach' : 'menu.confirmDelete') }}
        </button>
      </div>
    </dialog>
  </div>
</template>
<style scoped>
h2,
#remove-note {
  overflow-wrap: anywhere;
}
.danger {
  color: #ffd5ca;
  background:
    linear-gradient(#9b3d34d9, #6e2425e6),
    var(--stone) 0 0 / 96px;
}
.danger:is(:hover, :focus-visible):enabled {
  background:
    linear-gradient(#c44e3ace, #902326ce),
    var(--stone) 0 0 / 96px;
}
</style>
