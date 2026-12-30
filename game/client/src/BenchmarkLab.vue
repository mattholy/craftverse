<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { t, msg, failure } from './i18n'
import init, { Garden, open_garden, workload, type Scene } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'
import { phases, summarize, type Sample } from './benchmark'

const canvas = ref<HTMLCanvasElement>()
const status = shallowRef(msg('lighting.connecting'))
const rows = shallowRef<ReturnType<typeof summarize>[]>([])
const busy = ref(true)
const report = ref('')
let host: Scene | undefined
let garden: Garden | undefined
let generation = 0
const next = () => new Promise<number>((resolve) => requestAnimationFrame(resolve))
function release() {
  generation++
  host?.free()
  host = undefined
  garden?.free()
  garden = undefined
}
function fail(error: unknown) {
  release()
  busy.value = false
  status.value = failure(error)
}

async function run() {
  release()
  const id = generation
  busy.value = true
  rows.value = []
  report.value = ''
  status.value = msg('lighting.connecting')
  try {
    const { memory } = await init({ module_or_path: url })
    const view = canvas.value
    if (!view || id !== generation) return
    const scene = await open_garden(view)
    if (id !== generation) return scene.free()
    host = scene
    scene.on_lost((detail) => {
      if (id === generation) fail('cv:lost:' + detail)
    })
    const world = (garden = new Garden())
    const [seed, frames, warmup] = workload()
    status.value = msg('benchmark.warmup', { seed: seed!, ms: warmup! })
    const start = performance.now()
    let faces = world.remesh()
    const initialMeshMs = performance.now() - start
    const shade = () => scene.shade(world, 720, true, true)
    shade()
    const initialUpload = scene.mesh_bytes() + 16
    const draw = (frame: number) => scene.capture(view.width, view.height, frame)
    const until = performance.now() + warmup!
    do {
      draw(0)
      await next()
      if (id !== generation) return
    } while (performance.now() < until)
    for (const phase of phases) {
      status.value = msg(`benchmark.${phase}`)
      const samples: Sample[] = []
      let previous = await next()
      if (id !== generation) return
      for (let i = 0; i < frames!; i++) {
        const begin = performance.now()
        let mesh = null,
          uploaded = 16
        if (phase === 'edit') {
          world.edit()
          const before = performance.now()
          faces = world.remesh()
          mesh = performance.now() - before
          shade()
          uploaded += scene.mesh_bytes() + 16
        }
        draw(phase === 'flight' ? i : 0)
        const cpu = performance.now() - begin
        const current = await next()
        if (id !== generation) return
        samples.push({
          interval: current - previous,
          mesh,
          uploaded,
          cpu,
          faces,
          wasm: memory.buffer.byteLength,
          gpuBuffers: scene.mesh_bytes() + 32,
        })
        previous = current
      }
      rows.value = [...rows.value, summarize(phase, samples)]
    }
    const uploaded = rows.value.reduce((sum, row) => sum + row.uploaded, initialUpload)
    report.value = JSON.stringify({
      sha: __SHA__,
      dirty: __DIRTY__,
      seed,
      frames,
      warmup,
      initialMeshMs,
      initialUpload,
      width: view.width,
      height: view.height,
      rows: rows.value,
    })
    status.value = msg('benchmark.summary', {
      faces,
      kb: Math.ceil(uploaded / 1024),
      mb: memory.buffer.byteLength / 1048576,
    })
    busy.value = false
  } catch (error) {
    if (id === generation) fail(error)
  }
}
onMounted(run)
onBeforeUnmount(release)
</script>
<template>
  <div class="benchmark">
    <header>
      <h2>{{ t('benchmark.title') }}</h2>
      <output role="status">{{ t(status) }}</output>
    </header>
    <canvas ref="canvas" width="1920" height="1080" :aria-label="t('benchmark.canvas')"></canvas>
    <section :aria-label="t('benchmark.frames')" data-testid="benchmark" :data-report="report">
      <div v-for="row in rows" :key="row.phase">
        <strong>{{ t(`benchmark.${row.phase}`) }}</strong>
        <span v-for="(ms, key) in row.frames" :key="key">{{ key }} {{ ms?.toFixed(1) }} ms</span>
        <small>{{ t('benchmark.long', { count: row.long }) }}</small>
      </div>
    </section>
    <button :disabled="busy" @click="run">{{ t('benchmark.run') }}</button>
  </div>
</template>
<style scoped>
header,
section {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  flex-wrap: wrap;
  gap: 12px;
}
header {
  letter-spacing: normal;
}
output,
small {
  color: #a4d9cc;
}
canvas {
  display: block;
  position: static;
  width: 100%;
  height: auto;
}
section {
  margin: 16px 0;
  font: 14px/1.8 monospace;
}
strong,
small {
  display: block;
}
span {
  margin: 0 12px 0 0;
}
button {
  margin-bottom: 18px;
}
button:disabled {
  opacity: 0.5;
  cursor: wait;
}
</style>
