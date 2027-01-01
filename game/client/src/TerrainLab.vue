<script setup lang="ts">
import { t, msg, failure } from './i18n'
import { shallowRef, onMounted, onUnmounted, ref } from 'vue'
import url from './generated/terrain.wasm?url'
import { TerrainPool } from './streaming/pool'
import { Horizon, point, height } from './streaming/horizon'
import { Relief } from './streaming/relief'
const message = shallowRef(msg('terrain.loading'))
const canvas = ref<HTMLCanvasElement>()
const first = ref(0),
  complete = ref(0),
  peak = ref(0),
  count = ref(0),
  total = ref(0),
  covered = ref(0)
const cursor = ref('')
const controller = new AbortController()
let frame = 0
let relief: Relief
let horizon: Horizon
function inspect(event: PointerEvent) {
  const bounds = canvas.value!.getBoundingClientRect()
  const i = relief?.inspect(
    (event.clientX - bounds.left) / bounds.width,
    (event.clientY - bounds.top) / bounds.height,
  )
  if (i === undefined || i < 0) {
    cursor.value = ''
    return
  }
  const { x, z } = point(i)
  cursor.value = 'X ' + x + '   Y ' + height(horizon.samples[i]!) + '   Z ' + z
}

const mode = (workers: number) =>
  workers ? msg('terrain.workers', { count: workers }) : msg('terrain.single')
const checking = ref(false)
let disposed = false
let pool: TerrainPool | undefined
let reference: TerrainPool | undefined
onMounted(async () => {
  try {
    const start = performance.now()
    relief = new Relief(canvas.value!)
    const response = await fetch(url, { signal: controller.signal })
    if (!response.ok) throw new Error('cv:terrainHttp:' + response.status)
    const module = await WebAssembly.compile(await response.arrayBuffer())
    if (disposed) return
    horizon = new Horizon(module)
    pool = new TerrainPool(module, 4)
    reference = new TerrainPool(module, 0)
    total.value = horizon.total
    message.value = msg('terrain.sampling')
    const paint = () => {
      frame = 0
      if (disposed) return
      relief.draw(horizon)
      const elapsed = Math.ceil(performance.now() - start)
      count.value = horizon.completed
      covered.value = horizon.covered
      if (!first.value) first.value = elapsed
      if (horizon.peak >= 0) peak.value = height(horizon.samples[horizon.peak]!)
      if (count.value === total.value) {
        complete.value = elapsed
        message.value = msg('terrain.sampled', { mode: mode(pool!.workers) })
      }
    }
    await horizon.stream(pool, controller.signal, () => {
      if (!frame) frame = requestAnimationFrame(paint)
    })
  } catch (error) {
    if (!disposed) {
      controller.abort()
      cancelAnimationFrame(frame)
      pool?.close()
      reference?.close()
      message.value = failure(error)
    }
  }
})
async function compare() {
  if (!pool || !reference || checking.value) return
  checking.value = true
  try {
    const jobs = Array.from({ length: 4 }, (_, i) => ({
      instance: 'craftverse:world:overworld',
      seed: 42n,
      kind: 'section' as const,
      x: BigInt(i - 2),
      y: 6n,
      z: 0n,
    }))
    const values: Int32Array[] = []
    for (let i = 0; i < jobs.length; i += pool.capacity) {
      values.push(...(await Promise.all(jobs.slice(i, i + pool.capacity).map((j) => pool!.run(j)))))
    }
    for (const [i, job] of jobs.entries()) {
      const expected = await reference.run(job)
      if (expected.length !== 4096 || !expected.every((v, k) => values[i]?.[k] === v))
        throw new Error('cv:section')
    }
    message.value = msg('terrain.verified', {
      mode: mode(pool.workers),
      count: values.reduce((total, data) => total + data.length, 0),
    })
  } catch (error) {
    message.value = failure(error)
  } finally {
    checking.value = false
  }
}
onUnmounted(() => {
  disposed = true
  controller.abort()
  cancelAnimationFrame(frame)
  pool?.close()
  reference?.close()
})
</script>
<template>
  <div class="caption">
    <h2>{{ t('terrain.ridge') }}</h2>
    <small>{{ t('terrain.caption', { seed: 42, radius: 4096 }) }}</small>
  </div>
  <div class="preview">
    <canvas
      ref="canvas"
      :aria-label="t('terrain.canvas', { seed: 42 })"
      @pointermove="inspect"
      @pointerleave="cursor = ''"
    ></canvas>
    <div class="coords">{{ cursor || t('terrain.hint', { step: 32 }) }}</div>
    <div class="bar" :style="{ width: (total ? (100 * count) / total : 0) + '%' }"></div>
  </div>
  <div
    class="metrics"
    data-testid="terrain"
    :data-ready="!!complete"
    :data-peak="peak"
    :data-covered="covered"
    :data-first="first"
    :data-complete="complete"
  >
    <div>
      {{ t('terrain.tiles') }}<b>{{ count }} / {{ total || '—' }}</b>
    </div>
    <div>
      {{ t('terrain.peak') }}<b>{{ peak || '—' }} m</b>
    </div>
    <div>
      {{ t('terrain.first') }}<b>{{ first || '—' }} ms</b>
    </div>
    <div>
      {{ t('terrain.complete') }}<b>{{ complete || '—' }} ms</b>
    </div>
  </div>
  <p role="status">{{ t(message) }}</p>
  <button :disabled="!complete || checking" @click="compare">
    {{ t(checking ? 'terrain.checking' : 'terrain.compare') }}
  </button>
</template>
<style scoped>
.caption {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 6px;
  flex-wrap: wrap;
  margin-bottom: 18px;
}
h2 {
  margin: 0;
}
small,
.metrics {
  color: #b6cbce;
}
.preview {
  position: relative;
}
canvas {
  position: static;
  display: block;
  width: 100%;
  height: auto;
  cursor: crosshair;
  image-rendering: pixelated;
}
.coords {
  position: absolute;
  left: 10px;
  bottom: 10px;
  padding: 6px 9px;
  background: #132539da;
  color: #fff2cd;
  pointer-events: none;
  font: 12px monospace;
  white-space: pre;
}
.bar {
  position: absolute;
  bottom: 0;
  height: 3px;
  background: #ffda87;
}
.metrics {
  display: grid;
  grid-template-columns: repeat(4, 1fr);
  padding: 20px 0;
  border-bottom: 1px solid #ffffff26;
  font-size: 0.85rem;
  gap: 14px;
}
b {
  display: block;
  font: 600 clamp(16px, 2vw, 23px) monospace;
  color: #fff5df;
  margin-top: 5px;
}
p {
  font: 14px monospace;
  color: #ffda87;
  min-height: 1.4em;
}
button {
  margin-right: 14px;
}
button:disabled {
  opacity: 0.6;
  cursor: wait;
}
@media (max-width: 640px) {
  .metrics {
    grid-template-columns: 1fr 1fr;
  }
  button {
    padding: 12px;
  }
}
</style>
