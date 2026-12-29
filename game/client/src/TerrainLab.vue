<script setup lang="ts">
import { onMounted, onUnmounted, ref } from 'vue'
import url from './generated/terrain.wasm?url'
import { TerrainPool } from './streaming/pool'
const message = ref('准备地形模块…')
const checking = ref(false)
let disposed = false
let pool: TerrainPool | undefined
let reference: TerrainPool | undefined
onMounted(async () => {
  try {
    const response = await fetch(url)
    if (!response.ok) throw new Error('Terrain HTTP ' + response.status)
    const module = await WebAssembly.compile(await response.arrayBuffer())
    if (disposed) return
    pool = new TerrainPool(module, 4)
    reference = new TerrainPool(module, 0)
    message.value = '可以校验分段'
  } catch (error) {
    message.value = String(error)
  }
})
async function compare() {
  if (!pool || !reference || checking.value) return
  checking.value = true
  try {
    const jobs = Array.from({ length: 4 }, (_, i) => ({
      instance: 'craftverse:home',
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
        throw new Error('分段结果不一致')
    }
    message.value = (pool.workers ? pool.workers + ' Worker' : '单线程') + ' · 16,384 格一致'
  } catch (error) {
    message.value = String(error)
  } finally {
    checking.value = false
  }
}
onUnmounted(() => {
  disposed = true
  pool?.close()
  reference?.close()
})
</script>
<template>
  <h2>地形实验室</h2>
  <p role="status">{{ message }}</p>
  <button :disabled="!pool || checking" @click="compare">校验分段</button>
</template>
