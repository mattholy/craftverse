<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref } from 'vue'

// Wide 64×64 skin layout. Each tuple gives position, dimensions, then the
// front UV of the body part and of its outer clothing layer.
const parts = [
  [4, 0, 8, 8, 8, 8, 8, 40, 8],
  [4, 8, 8, 12, 4, 20, 20, 20, 36],
  [0, 8, 4, 12, 4, 44, 20, 44, 36],
  [12, 8, 4, 12, 4, 36, 52, 52, 52],
  [4, 20, 4, 12, 4, 4, 20, 4, 36],
  [8, 20, 4, 12, 4, 20, 52, 4, 52],
] as const
const px = (v: number) => v + 'px'
const model = parts.map(([x, y, w, h, d, u, v, outerU, outerV]) => {
  const face = (du: number, dv: number, width: number, height: number, transform: string) => ({
    width: px(width),
    height: px(height),
    left: px((w - width) / 2),
    top: px((h - height) / 2),
    backgroundPosition: px(-u - du) + ' ' + px(-v - dv),
    '--outer-uv': px(-outerU - du) + ' ' + px(-outerV - dv),
    transform,
  })
  return {
    style: { left: px(x), top: px(y), width: px(w), height: px(h) },
    faces: [
      face(0, 0, w, h, 'translateZ(' + px(d / 2) + ')'),
      face(-d, 0, d, h, 'rotateY(-90deg) translateZ(' + px(w / 2) + ')'),
      face(w, 0, d, h, 'rotateY(90deg) translateZ(' + px(w / 2) + ')'),
      face(0, -d, w, d, 'rotateX(90deg) translateZ(' + px(h / 2) + ')'),
      face(w, -d, w, d, 'rotateX(-90deg) translateZ(' + px(h / 2) + ')'),
    ],
  }
})
const windowEl = ref<HTMLElement>()
const yaw = ref(0)
const pitch = ref(0)
function look(e: MouseEvent) {
  const box = windowEl.value!.getBoundingClientRect()
  yaw.value = Math.atan((e.clientX - box.left - box.width / 2) / box.height)
  pitch.value = Math.atan((box.top + box.height / 5 - e.clientY) / box.height)
}
onMounted(() => window.addEventListener('mousemove', look))
onBeforeUnmount(() => window.removeEventListener('mousemove', look))
</script>
<template>
  <div class="skin-preview" ref="windowEl" aria-hidden="true">
    <div
      class="model"
      :style="{ transform: `scale(1.85) rotateX(${pitch * 5}deg) rotateY(${yaw * 21}deg)` }"
    >
      <div
        v-for="(part, i) in model"
        :key="i"
        class="part"
        :style="[
          part.style,
          i === 0 ? { transform: `rotateY(${yaw * 14}deg) rotateX(${pitch * 20}deg)` } : {},
        ]"
      >
        <div v-for="(face, j) in part.faces" :key="j" class="skin-face" :style="face"></div>
      </div>
    </div>
  </div>
</template>
<style scoped>
.skin-preview {
  position: absolute;
  left: 26px;
  top: 8px;
  width: 49px;
  height: 70px;
  overflow: hidden;
  pointer-events: none;
}
.model,
.part {
  position: absolute;
  transform-style: preserve-3d;
}
.model {
  width: 16px;
  height: 32px;
  left: 16px;
  top: 19px;
}
.skin-face,
.skin-face::after {
  position: absolute;
  background: var(--pack-player_skin) no-repeat;
  background-size: 64px 64px;
  image-rendering: pixelated;
  backface-visibility: hidden;
}
.skin-face::after {
  content: '';
  inset: 0;
  background-position: var(--outer-uv);
}
</style>
