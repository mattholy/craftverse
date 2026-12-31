<script setup lang="ts">
import { ref, onMounted, onUnmounted } from 'vue'
import { draw } from './landscape'
import valley from './mill.png'
const art = new Image()

const surface = ref<HTMLCanvasElement>()
let observer: ResizeObserver
let dpi: MediaQueryList
function resize() {
  const el = surface.value!
  el.width = Math.round(el.clientWidth * devicePixelRatio)
  el.height = Math.round(el.clientHeight * devicePixelRatio)
  if (art.naturalWidth) {
    const scale = Math.max(el.width / art.naturalWidth, el.height / art.naturalHeight)
    const w = scale * art.naturalWidth,
      h = scale * art.naturalHeight
    el.getContext('2d')!.drawImage(art, (el.width - w) / 2, (el.height - h) / 2, w, h)
  } else draw(el)
  dpi?.removeEventListener('change', resize)
  dpi = matchMedia('(resolution: ' + devicePixelRatio + 'dppx)')
  dpi.addEventListener('change', resize)
}
onMounted(() => {
  art.onload = resize
  art.src = valley
  observer = new ResizeObserver(resize)
  observer.observe(surface.value!)
  resize()
})
onUnmounted(() => {
  art.onload = null
  observer.disconnect()
  dpi.removeEventListener('change', resize)
})
</script>
<template><canvas ref="surface" aria-hidden="true"></canvas></template>
