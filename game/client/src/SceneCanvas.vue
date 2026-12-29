<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { draw } from './landscape'

const surface = ref<HTMLCanvasElement>()
let observer: ResizeObserver
let dpi: MediaQueryList
function resize() {
  const el = surface.value!
  el.width = Math.round(el.clientWidth * devicePixelRatio)
  el.height = Math.round(el.clientHeight * devicePixelRatio)
  draw(el)
  dpi?.removeEventListener('change', resize)
  dpi = matchMedia('(resolution: ' + devicePixelRatio + 'dppx)')
  dpi.addEventListener('change', resize)
}
onMounted(() => {
  observer = new ResizeObserver(resize)
  observer.observe(surface.value!)
  resize()
})
onUnmounted(() => {
  observer.disconnect()
  dpi.removeEventListener('change', resize)
})
</script>
<template><canvas ref="surface" aria-hidden="true"></canvas></template>
