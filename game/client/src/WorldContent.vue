<script setup lang="ts">
import { computed, onMounted, ref, shallowRef, watch } from 'vue'
import { t } from './i18n'
import { listWorlds, type World } from './worlds'
import { setTrail, trailEnabled } from './ui/worldTrail'

const props = defineProps<{ section: 'mods' | 'textures'; world?: World }>()
const emit = defineEmits<{ trailChange: [] }>()
const targetId = defineModel<string>({ required: true })
const worlds = shallowRef<World[]>([])
const target = computed(() => props.world ?? worlds.value.find((w) => w.id === targetId.value))
const state = ref<'loading' | 'failed' | 'ready'>(props.world ? 'ready' : 'loading')
const enabled = ref(false)
const failed = ref(false)

async function load() {
  state.value = 'loading'
  try {
    const { list } = await listWorlds()
    // External folders are read-only and cannot be played in place.
    worlds.value = list.filter((w) => !w.folder)
    if (!target.value) targetId.value = worlds.value.length === 1 ? worlds.value[0]!.id : ''
    state.value = 'ready'
  } catch {
    state.value = 'failed'
  }
}
onMounted(() => {
  if (!props.world) void load()
})
watch(
  target,
  (world) => {
    failed.value = false
    enabled.value = !!world && props.section === 'mods' && trailEnabled(world.id)
  },
  { immediate: true },
)

function toggle(event: Event) {
  if (!target.value) return
  const input = event.target as HTMLInputElement
  try {
    setTrail(target.value.id, input.checked)
    enabled.value = input.checked
    failed.value = false
    if (props.world) emit('trailChange')
  } catch {
    input.checked = enabled.value
    failed.value = true
  }
}
</script>

<template>
  <div class="world-content">
    <p v-if="state === 'loading'" role="status">{{ t('app.loading') }}</p>
    <template v-else-if="state === 'failed'">
      <p role="alert">{{ t('menu.readError') }}</p>
      <button type="button" @click="load">{{ t('app.retry') }}</button>
    </template>
    <template v-else>
      <h3 v-if="world">{{ t('settings.currentWorld', { name: world.name }) }}</h3>
      <label v-else-if="worlds.length">
        {{ t('menu.choose') }}
        <select v-model="targetId">
          <option disabled value="">{{ t('menu.choose') }}</option>
          <option v-for="item in worlds" :value="item.id" :key="item.id">{{ item.name }}</option>
        </select>
      </label>
      <p v-else>{{ t('settings.worldRequired') }}</p>
      <label v-if="target && section === 'mods'">
        {{ t('settings.trail') }}
        <input type="checkbox" :checked="enabled" @change="toggle" />
      </label>
      <p v-if="failed" role="alert">{{ t('settings.worldWriteError') }}</p>
      <p>{{ t(section === 'mods' ? 'settings.modsHint' : 'settings.texturesHint') }}</p>
    </template>
  </div>
</template>

<style scoped>
.world-content {
  width: min(94%, calc(308 * var(--unit)));
  margin: calc(8dvh / var(--menu-scale)) auto 0;
  overflow-wrap: anywhere;
  font-size: calc(8 * var(--unit));
}
h3 {
  color: #ffe297;
  font: inherit;
}
label {
  text-align: left;
}
select {
  text-overflow: ellipsis;
}
input {
  flex: none;
  width: 20px;
  height: 20px;
}
[role='alert'] {
  color: #ffb2a1;
}
</style>
