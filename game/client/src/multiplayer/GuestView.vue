<script setup lang="ts">
import { computed, watchEffect, onMounted, onUnmounted, ref } from 'vue'
import GameDialog from '../GameDialog.vue'
import KeyGuide from '../KeyGuide.vue'
import { binding, preferences, directions } from '../settings'
import { view } from './view'
import { t } from '../i18n'
import type { Replica } from './replica'
const { game } = defineProps<{ game: Replica }>()
const { pose } = game
const horizon = computed(() =>
  game.far.value.reduce(
    (hash, tile) => tile.reduce((h, n) => (Math.imul(h, 31) + n) >>> 0, hash),
    0,
  ),
)
const settings = preferences()
const movement = [
  ...directions.map((k) => settings[k]),
  settings.jump,
  settings.sprint,
  settings.crouch,
  settings.crawl,
]
const keys = new Set<string>()
const paused = ref(false)
function pause() {
  keys.clear()
  paused.value = true
}
function loseFocus() {
  if (screen.value && screen.value === document.activeElement) pause()
}
function visibility() {
  if (document.hidden) loseFocus()
}
const screen = ref<HTMLCanvasElement>()
let draw: ReturnType<typeof view> | undefined
watchEffect(() => {
  if (!screen.value || !pose.value) return
  draw ??= view(screen.value)
  draw(game)
})
let timer = 0
function key(e: KeyboardEvent) {
  if (!movement.includes(binding(e.code))) return
  e.preventDefault()
  if (e.code === settings.crawl) {
    if (e.type === 'keydown' && !e.repeat) {
      if (!keys.delete(e.code)) keys.add(e.code)
    }
  } else if (e.type === 'keydown') {
    if ([settings.jump, settings.sprint, settings.crouch].includes(binding(e.code)))
      keys.delete(settings.crawl)
    keys.add(e.code)
  } else keys.delete(e.code)
}
function turn(e: PointerEvent) {
  if (e.buttons !== 1) return
  game.turn(e)
}
onMounted(() => {
  window.addEventListener('blur', loseFocus)
  document.addEventListener('visibilitychange', visibility)
  timer = window.setInterval(() => game.move(keys, performance.now(), settings), 50)
})
onUnmounted(() => {
  window.removeEventListener('blur', loseFocus)
  document.removeEventListener('visibilitychange', visibility)
  clearInterval(timer)
})
</script>
<template>
  <section
    v-if="pose"
    class="replica"
    :data-sum="game.checksum.value"
    :data-last="pose.last"
    :data-peers="pose.peers.length"
    :data-horizon="horizon"
    :data-far="game.far.value.length"
    :data-scope="pose.scope"
    :data-eye="pose.eye.join(',')"
    :data-tick="pose.tick"
  >
    <div class="viewport">
      <canvas
        width="864"
        height="486"
        :data-tiles="game.tiles.value.size"
        ref="screen"
        tabindex="0"
        :aria-label="t('online.presence')"
        @pointermove="turn"
        @keydown.esc.stop.prevent="pause"
        @keydown="key"
        @keyup="key"
        @blur="keys.clear()"
      />
      <KeyGuide v-if="settings.guide && !paused" guest :settings="settings" />
    </div>
    <GameDialog
      v-if="paused"
      :title="t('settings.pauseTitle')"
      :back="t('settings.resume')"
      @close="paused = false"
    />
    <p>{{ pose.scope }} · {{ pose.eye.map((n) => n.toFixed(1)).join(' / ') }}</p>
    <small>{{ t('online.presence') }}</small>
    <p class="network" :data-loss="game.metrics.value.loss">
      {{ t('online.metrics', game.metrics.value) }}
    </p>
    <small v-if="game.kiln.value">{{ t('online.kiln', { progress: game.kiln.value }) }}</small>
    <p>{{ t(pose.build ? 'online.member' : 'online.visitor') }}</p>
    <div v-if="pose.build" class="actions">
      <button type="button" :disabled="game.pending.value" @click="game.order('strike')">
        {{ t('online.strike') }}
      </button>
      <button
        type="button"
        :disabled="game.pending.value || game.checksum.value === undefined || !pose.target.length"
        @click="game.edit(false)"
      >
        {{ t('online.dig') }}
      </button>
      <button
        type="button"
        :disabled="game.pending.value || game.checksum.value === undefined || !pose.target.length"
        @click="game.edit(true)"
      >
        {{ t('online.place') }}
      </button>
      <button
        type="button"
        v-for="d in game.travel.value"
        :key="d"
        :disabled="game.pending.value || d === pose.scope"
        @click="game.order({ game: { travel: d } })"
      >
        {{ d }}
      </button>
    </div>
    <small class="receipt" :data-result="game.receipt.value" v-if="game.receipt.value">{{
      t(game.receipt.value === 'ok' ? 'online.changed' : 'online.rejected')
    }}</small>
    <p class="bag">
      {{
        game.bag.value
          .filter(Boolean)
          .map((s) => t('online.stack', s!))
          .join(' · ')
      }}
    </p>
  </section>
</template>
<style scoped>
.viewport {
  position: relative;
}
.viewport::after {
  content: '';
  position: absolute;
  pointer-events: none;
  left: 50%;
  top: 50%;
  width: 12px;
  height: 12px;
  transform: translate(-50%, -50%);
  background:
    linear-gradient(white, white) center/2px 100% no-repeat,
    linear-gradient(white, white) center/100% 2px no-repeat;
  mix-blend-mode: difference;
}
canvas {
  position: static;
  height: auto;
  display: block;
  width: 100%;
  aspect-ratio: 16/9;
  background: #85bad7;
  cursor: crosshair;
}
canvas:focus {
  outline: 2px solid #ffd467;
}
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  justify-content: center;
}
.bag {
  overflow-wrap: anywhere;
  font-size: 13px;
}
p {
  margin: 4px;
}
</style>
