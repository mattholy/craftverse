<script setup lang="ts">
import { shallowRef, ref } from 'vue'
import type { Play } from './generated/gpu.js'
import { t } from './i18n'

const props = defineProps<{ host: Play; label: (id: string) => string }>()
const emit = defineEmits<{ change: [] }>()
const epoch = props.host.epoch()
const sky = shallowRef(
  JSON.parse(props.host.command(epoch, '"climate"')) as {
    night: boolean
    rain: boolean
    rest: boolean
  } | null,
)
function rest() {
  if (props.host.command(epoch, '"rest"') === 'ok') {
    sky.value = JSON.parse(props.host.command(epoch, '"climate"'))
    refresh()
    emit('change')
  }
}
interface MapData {
  gate: boolean
  travel: string[]
  ticks: number
  position: number[]
  instance: string
  tiles: [number | null, boolean][]
  marks: number[][]
  visited: number
  pinned: boolean
}
const view = shallowRef<MapData>()
const refused = ref<string>()
function travel(id: string, entry = false) {
  refused.value =
    props.host.command(epoch, JSON.stringify({ travel: id, entry })) !== 'ok' ? id : undefined
  if (!refused.value) {
    sky.value = JSON.parse(props.host.command(epoch, '"climate"'))
    full.value = false
    refresh()
    emit('change')
  }
}
const full = ref(false)
function refresh() {
  view.value = JSON.parse(props.host.command(epoch, '"atlas"'))
}
function pin() {
  full.value = props.host.command(epoch, '"pin"') !== 'ok'
  if (!full.value) {
    refresh()
    emit('change')
  }
}
</script>
<template>
  <section class="atlas">
    <button class="quiet" :aria-expanded="!!view" @click="view ? (view = undefined) : refresh()">
      {{ t('fieldMap.title') }}
    </button>
    <div v-if="view" class="sheet">
      <div class="tiles" aria-hidden="true">
        <span
          v-for="([color, marked], i) in view.tiles"
          :key="i"
          :style="{
            backgroundColor: color === null ? '#192f3d' : '#' + color.toString(16).padStart(6, '0'),
          }"
          :class="{ marked, here: i === 60 }"
          >{{ i === 60 ? '●' : marked ? '◆' : '' }}</span
        >
      </div>
      <div>
        <strong>{{ t('fieldMap.coords', { point: view.position.join(' · ') }) }}</strong>
        <p>{{ label(view.instance) }} · {{ t('fieldMap.visited', { count: view.visited }) }}</p>
        <p v-if="sky">
          {{ sky.night ? t('fieldMap.night') : t('fieldMap.day') }} ·
          {{ sky.rain ? t('fieldMap.rain') : t('fieldMap.clear') }}
        </p>
        <button v-if="sky?.rest" class="quiet" @click="rest">{{ t('fieldMap.rest') }}</button>
        <template v-if="view.travel.length">
          <p>{{ t('fieldMap.elapsed', { seconds: Math.floor(view.ticks / 60) }) }}</p>
          <button
            v-for="id in view.travel.filter((id) => id !== view?.instance)"
            :key="id"
            class="quiet"
            :data-travel="id"
            @click="travel(id)"
          >
            {{ t('fieldMap.travel', { name: label(id) }) }}
          </button>
          <p v-if="view.gate">{{ t('fieldMap.gate') }}</p>
          <p v-if="refused" role="alert">
            {{ t('fieldMap.refused') }}
            <button class="quiet" @click="travel(refused, true)">
              {{ t('fieldMap.entry', { name: label(refused) }) }}
            </button>
          </p>
        </template>
        <small>{{ t('fieldMap.legend') }}</small>
        <button class="quiet pin" @click="pin">
          {{ t(view.pinned ? 'fieldMap.remove' : 'fieldMap.add') }}
        </button>
        <p v-if="full" role="alert">{{ t('fieldMap.full') }}</p>
        <ul>
          <li v-for="mark in view.marks" :key="mark.join()">{{ mark.join(' · ') }}</li>
        </ul>
      </div>
    </div>
  </section>
</template>
<style scoped>
.sheet {
  display: flex;
  gap: 22px;
  flex-wrap: wrap;
  background: #0a1e2b;
  padding: 16px;
  margin: 8px 0 18px;
  border-radius: 6px;
  font-variant-numeric: tabular-nums;
}
.tiles {
  display: grid;
  grid-template-rows: repeat(11, 1fr);
  grid-template-columns: repeat(11, 1fr);
  gap: 2px;
  width: min(253px, 75vw);
  aspect-ratio: 1;
  align-self: start;
}
.tiles span {
  display: grid;
  place-items: center;
  font-size: 12px;
  line-height: 1;
  color: white;
  text-shadow: 0 1px 3px #09121a;
}
.marked {
  outline: 2px solid #ffda87;
}
.here {
  border-radius: 50%;
  outline: 2px solid white;
}
small {
  display: block;
  margin-top: 10px;
}
.sheet p {
  margin: 5px 0;
}
.pin {
  display: block;
  margin: 12px 0;
}
ul {
  max-height: 100px;
  overflow: auto;
  padding-left: 20px;
  color: #ffda87;
}
</style>
