<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import { t } from '../i18n'
import type { Replica } from './replica'
const { game } = defineProps<{ game: Replica }>()
const { pose } = game
const keys = new Set<string>()
const screen = ref<HTMLCanvasElement>()
let timer = 0
function key(e: KeyboardEvent) {
  if (!['KeyW', 'KeyS', 'KeyA', 'KeyD', 'Space'].includes(e.code)) return
  e.preventDefault()
  if (e.type === 'keydown') keys.add(e.code)
  else keys.delete(e.code)
}
function turn(e: PointerEvent) {
  if (e.buttons !== 1) return
  game.turn(e)
}
onMounted(() => {
  timer = window.setInterval(() => game.move(keys), 50)
})
onUnmounted(() => clearInterval(timer))
</script>
<template>
  <section v-if="pose" class="replica" :data-eye="pose.eye.join(',')" :data-tick="pose.tick">
    <canvas
      ref="screen"
      tabindex="0"
      :aria-label="t('online.presence')"
      @pointermove="turn"
      @keydown="key"
      @keyup="key"
      @blur="keys.clear()"
    />
    <p>{{ pose.scope }} · {{ pose.eye.map((n) => n.toFixed(1)).join(' / ') }}</p>
    <small>{{ t('online.presence') }}</small>
  </section>
</template>
<style scoped>
canvas {
  display: block;
  width: 100%;
  aspect-ratio: 16/9;
  background: #85bad7;
  cursor: crosshair;
}
canvas:focus {
  outline: 2px solid #ffd467;
}
p {
  margin: 4px;
}
</style>
