<script setup lang="ts">
import { ref, watchEffect } from 'vue'
import { pixels } from './art'
defineOptions({ inheritAttrs: false })
const props = defineProps<{ data: string; label: string }>()
const canvas = ref<HTMLCanvasElement>()
watchEffect(() => {
  const ctx = canvas.value?.getContext('2d')
  if (ctx) ctx.putImageData(pixels(props.data), 0, 0)
})
</script>
<template>
  <canvas ref="canvas" width="64" height="64" role="img" :aria-label="label"></canvas>
</template>
<style scoped>
canvas {
  position: static;
  width: 64px;
  height: 64px;
  image-rendering: pixelated;
}
</style>
