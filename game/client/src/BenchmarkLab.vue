<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import { t, msg, failure } from './i18n'
import init, { Garden, open_garden, workload, type Scene } from './generated/gpu.js'
import url from './generated/gpu_bg.wasm?url'
import { Resolution, phases, summarize, type Sample } from './benchmark'

const options = new URLSearchParams(location.search)
const radius = Number(options.get('radius') ?? 256)
const lod = options.get('lod') !== '0'
const adaptive = options.has('adaptive')
const canvas = ref<HTMLCanvasElement>()
const status = shallowRef(msg('lighting.connecting'))
const rows = shallowRef<ReturnType<typeof summarize>[]>([])
const busy = ref(true)
const night = ref(false)
const effect = ref('off')
const switching = ref(false)
const report = ref('')
let host: Scene | undefined
let garden: Garden | undefined
let generation = 0
const next = () => new Promise<number>((resolve) => requestAnimationFrame(resolve))
function release() {
  generation++
  night.value = false
  effect.value = 'off'
  switching.value = false
  host?.free()
  host = undefined
  garden?.free()
  garden = undefined
}
function fail(error: unknown) {
  release()
  report.value = ''
  busy.value = false
  status.value = failure(error)
}

function inspect() {
  if (!host || !garden || !canvas.value) return
  try {
    host.shade(garden, night.value ? 0 : 720, true, true)
    host.capture(canvas.value.width, canvas.value.height, 0)
  } catch (error) {
    fail(error)
  }
}
async function toggle() {
  const scene = host
  if (!scene || switching.value) return
  switching.value = true
  try {
    scene.clear_effect()
    if (effect.value !== 'off') {
      const bloom = await scene.prepare_effect(
        JSON.stringify({
          passes: [
            { op: 'bloom', input: effect.value === 'invalid' ? 'hud' : 'color', output: 'glow' },
          ],
        }),
      )
      if (host !== scene) return bloom.free()
      scene.set_effect(bloom)
    }
    status.value = msg(effect.value === 'off' ? 'lighting.ready' : 'lighting.withBloom')
  } catch (error) {
    if (host !== scene) return
    effect.value = 'off'
    scene.clear_effect()
    status.value = msg('lighting.fallback', { reason: failure(error) })
  } finally {
    if (host === scene) {
      switching.value = false
      inspect()
    }
  }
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
    const build = performance.now()
    const [planned, ready, reach, patches, bytes] = scene.valley(radius, lod)
    const terrain = { planned, ready, reach, patches, bytes, buildMs: performance.now() - build }
    if (!ready || planned !== ready) throw new Error('cv:coverage')
    const start = performance.now()
    let faces = world.remesh()
    const initialMeshMs = performance.now() - start
    const shade = () => scene.shade(world, 720, true, true)
    shade()
    const initialUpload = scene.mesh_bytes() + 16 + bytes!
    const resolution = new Resolution()
    const draw = (frame: number) => {
      const scale = options.has('reduced') ? 0.75 : resolution.scale
      scene.capture(1920 * scale, 1080 * scale, frame)
      return scale
    }
    let last = await next()
    if (id !== generation) return
    const until = performance.now() + warmup!
    do {
      draw(0)
      const now = await next()
      if (id !== generation) return
      if (adaptive) resolution.observe(now - last)
      last = now
    } while (performance.now() < until)
    for (const phase of phases) {
      status.value = msg(`benchmark.${phase}`)
      if (phase !== 'still') resolution.changeLoad()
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
        const scale = draw(phase === 'flight' ? i : 0)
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
          scale,
          gpuBuffers: scene.mesh_bytes() + 32 + bytes!,
        })
        if (adaptive) resolution.observe(current - previous)
        previous = current
      }
      rows.value = [...rows.value, summarize(phase, samples)]
    }
    const uploaded = rows.value.reduce((sum, row) => sum + row.uploaded, initialUpload)
    report.value = JSON.stringify({
      receipt: JSON.parse(world.receipt()),
      sha: __SHA__,
      dirty: __DIRTY__,
      seed,
      frames,
      warmup,
      initialMeshMs,
      initialUpload,
      terrain,
      radius,
      lod,
      adaptive,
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
    <footer>
      <button :disabled="busy || switching" @click="run">{{ t('benchmark.run') }}</button>
      <template v-if="report && !busy && host">
        <label
          ><input type="checkbox" v-model="night" :disabled="switching" @change="inspect" />{{
            t('benchmark.night')
          }}</label
        >
        <label
          >{{ t('lighting.effects') }}
          <select v-model="effect" :disabled="switching" @change="toggle">
            <option value="off">{{ t('lighting.off') }}</option>
            <option value="bloom">{{ t('lighting.bloom') }}</option>
            <option value="invalid">{{ t('lighting.invalid') }}</option>
          </select>
        </label>
      </template>
    </footer>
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
footer {
  display: flex;
  align-items: center;
  gap: 20px;
  flex-wrap: wrap;
  letter-spacing: normal;
  margin-bottom: 18px;
}
select {
  background: #112032;
  color: inherit;
  padding: 6px;
}
button:disabled {
  opacity: 0.5;
  cursor: wait;
}
</style>
