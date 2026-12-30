<script setup lang="ts">
import { t, msg, failure } from './i18n'
import { shallowRef, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import init, { Garden, open_garden, type Scene } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'

const canvas = ref<HTMLCanvasElement>()
const hour = ref(12)
const angle = ref(28)
const ao = ref(true)
const cycle = ref(true)
const status = shallowRef(msg('lighting.connecting'))
let scene: Scene | undefined
let garden: Garden | undefined
let attempt = 0
const ready = ref(false)
const effect = ref('off')
const pending = ref(false)
async function changeEffect() {
  const host = scene
  if (!host || pending.value) return
  pending.value = true
  try {
    if (effect.value === 'off') {
      host.clear_effect()
      status.value = msg('lighting.ready')
    } else {
      const node = {
        op: 'bloom',
        input: effect.value === 'invalid' ? 'hud' : 'color',
        output: 'glow',
      }
      const passes = effect.value === 'over' ? [node, node] : [node]
      const candidate = await host.prepare_effect(JSON.stringify({ passes }))
      if (host !== scene) return candidate.free()
      host.set_effect(candidate)
      status.value = msg('lighting.withBloom')
    }
  } catch (error) {
    if (host !== scene) return
    host.clear_effect()
    effect.value = 'off'
    status.value = msg('lighting.fallback', { reason: failure(error) })
  } finally {
    if (host === scene) {
      pending.value = false
      draw()
    }
  }
}
function release() {
  attempt++
  ready.value = false
  effect.value = 'off'
  pending.value = false
  scene?.free()
  scene = undefined
}
function fail(message: unknown) {
  release()
  status.value = failure(message)
}
function draw() {
  if (!scene || !canvas.value) return
  try {
    scene.draw(canvas.value.width, canvas.value.height, angle.value)
  } catch (error) {
    fail(error)
  }
}
function shade() {
  if (!scene || !garden) return
  try {
    scene.shade(garden, hour.value * 60, cycle.value, ao.value)
    draw()
  } catch (error) {
    fail(error)
  }
}
watch([hour, cycle, ao], shade)
watch(angle, draw)
async function connect() {
  const id = ++attempt
  status.value = msg('lighting.connecting')
  try {
    await init({ module_or_path: url })
    if (!canvas.value || id !== attempt) return
    garden ??= new Garden()
    const next = await open_garden(canvas.value)
    if (id !== attempt) return next.free()
    scene = next
    next.on_lost((detail) => {
      if (id === attempt) fail('cv:lost:' + detail)
    })
    shade()
    if (id !== attempt) return
    ready.value = true
    status.value = msg('lighting.ready')
  } catch (error) {
    if (id === attempt) fail(error)
  }
}
onMounted(connect)
onBeforeUnmount(() => {
  release()
  garden?.free()
})
</script>
<template>
  <div class="lab">
    <div class="heading">
      <h2>{{ t('lighting.title') }}</h2>
      <output role="status">{{ t(status) }}</output>
    </div>
    <div class="stage">
      <canvas ref="canvas" width="1280" height="720" :aria-label="t('lighting.canvas')"></canvas>
      <div class="hud" data-testid="hud">
        {{ t('lighting.hud', { hour: String(cycle ? hour : 12).padStart(2, '0'), angle }) }}
      </div>
    </div>
    <fieldset :disabled="!ready">
      <label><input type="checkbox" v-model="cycle" /> {{ t('lighting.cycle') }}</label>
      <label
        >{{ t('lighting.hour') }}
        <input type="range" min="0" max="23" v-model.number="hour" :disabled="!cycle"
      /></label>
      <label
        >{{ t('gpu.angle') }} <input type="range" min="0" max="360" v-model.number="angle"
      /></label>
      <label><input type="checkbox" v-model="ao" /> {{ t('lighting.ao') }}</label>
      <label
        >{{ t('lighting.effects') }}
        <select v-model="effect" :disabled="pending" @change="changeEffect">
          <option value="off">{{ t('lighting.off') }}</option>
          <option value="bloom">{{ t('lighting.bloom') }}</option>
          <option value="invalid">{{ t('lighting.invalid') }}</option>
          <option value="over">{{ t('lighting.over') }}</option>
        </select>
      </label>
    </fieldset>
    <button v-if="!ready && status.key !== 'lighting.connecting'" @click="connect">
      {{ t('lighting.retry') }}
    </button>
  </div>
</template>
<style scoped>
.heading,
fieldset {
  display: flex;
  align-items: center;
  flex-wrap: wrap;
  gap: 12px 24px;
  border: 0;
  padding: 0;
  margin: 0 0 16px;
}
.heading {
  justify-content: space-between;
}
h2 {
  margin: 0;
}
output {
  color: #a4d9cc;
  overflow-wrap: anywhere;
  font-size: 14px;
}
.stage {
  position: relative;
  background: #0e162c;
  margin-bottom: 18px;
}
canvas {
  position: static;
  display: block;
  width: 100%;
  height: auto;
}
.hud {
  position: absolute;
  left: 12px;
  top: 12px;
  padding: 6px 10px;
  background: #112032;
  font: bold 14px monospace;
  color: #fff4d4;
}
label {
  display: flex;
  gap: 6px;
  align-items: center;
  font-size: 14px;
}
select {
  color: inherit;
  background: #112032;
  border: 1px solid #567180;
  padding: 5px;
}
input {
  accent-color: #ffda87;
}
</style>
