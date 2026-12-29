<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, watch } from 'vue'
import init, { Garden, open_garden, type Scene } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'

const canvas = ref<HTMLCanvasElement>()
const hour = ref(12)
const angle = ref(28)
const ao = ref(true)
const cycle = ref(true)
const status = ref('正在连接 WebGPU…')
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
      status.value = '已呈现'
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
      status.value = '已呈现 · 辉光'
    }
  } catch (error) {
    if (host !== scene) return
    host.clear_effect()
    effect.value = 'off'
    status.value = String(error) + '，已恢复默认管线'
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
  status.value = String(message)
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
  status.value = '正在连接 WebGPU…'
  try {
    await init({ module_or_path: url })
    if (!canvas.value || id !== attempt) return
    garden ??= new Garden()
    const next = await open_garden(canvas.value)
    if (id !== attempt) return next.free()
    scene = next
    next.on_lost((detail) => {
      if (id === attempt) fail('设备已丢失，' + detail)
    })
    shade()
    if (id !== attempt) return
    ready.value = true
    status.value = '已呈现'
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
      <h2>光照实验室</h2>
      <output role="status">{{ status }}</output>
    </div>
    <div class="stage">
      <canvas ref="canvas" width="1280" height="720" aria-label="石径与灯亭"></canvas>
      <div class="hud" data-testid="hud">
        灯亭　/　{{ String(cycle ? hour : 12).padStart(2, '0') }}:00　·　{{ angle }}°
      </div>
    </div>
    <fieldset :disabled="!ready">
      <label><input type="checkbox" v-model="cycle" /> 昼夜</label>
      <label
        >时刻 <input type="range" min="0" max="23" v-model.number="hour" :disabled="!cycle"
      /></label>
      <label>视角 <input type="range" min="0" max="360" v-model.number="angle" /></label>
      <label><input type="checkbox" v-model="ao" /> 环境遮蔽</label>
      <label
        >后处理
        <select v-model="effect" :disabled="pending" @change="changeEffect">
          <option value="off">关闭</option>
          <option value="bloom">辉光</option>
          <option value="invalid">测试非法输入</option>
          <option value="over">测试超出预算</option>
        </select>
      </label>
    </fieldset>
    <button v-if="!ready && status !== '正在连接 WebGPU…'" @click="connect">重连</button>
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
