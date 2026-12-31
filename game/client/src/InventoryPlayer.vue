<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref } from 'vue'
import { body } from './identity/skin'
import type { Profile } from './identity/art'

const props = defineProps<{ texture?: string; model?: Profile['model']; label?: string }>()
// Four CSS pixels per texel keeps half-texel pivots and clothing offsets exact.
const px = (v: number) => v * 4 + 'px'
const parts = computed(() =>
  body(props.model ?? 'classic').map(({ x, y, w, h, faces }, i) => {
    const extra = i === 0 ? 0.5 : 0.25
    return {
      style: { left: px(x), top: px(y), width: px(w), height: px(h) },
      faces: faces.map(({ u, v, outerU, outerV, width, height, depth, rotation }) => ({
        width: px(width),
        height: px(height),
        left: px((w - width) / 2),
        top: px((h - height) / 2),
        backgroundPosition: px(-u) + ' ' + px(-v),
        '--outer-uv': px(-outerU) + ' ' + px(-outerV),
        '--clothing': `translateZ(${px(extra)}) scale(${1 + (2 * extra) / width},${1 + (2 * extra) / height})`,
        transform: rotation + ' translateZ(' + px(depth / 2) + ')',
      })),
    }
  }),
)
const windowEl = ref<HTMLElement>()
const yaw = ref(0)
const pitch = ref(0)
const angle = ref(-26)
let drag: number | undefined
function look(e: MouseEvent) {
  const box = windowEl.value!.getBoundingClientRect()
  yaw.value = Math.atan((e.clientX - box.left - box.width / 2) / box.height)
  pitch.value = Math.atan((box.top + box.height / 5 - e.clientY) / box.height)
}
function start(e: PointerEvent) {
  if (!props.texture || e.button !== 0) return
  windowEl.value!.setPointerCapture(e.pointerId)
  drag = e.clientX - angle.value
}
function rotate(e: PointerEvent) {
  if (drag !== undefined && windowEl.value?.hasPointerCapture(e.pointerId))
    angle.value = e.clientX - drag
}
onMounted(() => {
  if (!props.texture) window.addEventListener('mousemove', look)
})
onBeforeUnmount(() => window.removeEventListener('mousemove', look))
</script>
<template>
  <div
    class="skin-preview"
    ref="windowEl"
    :class="{ turntable: texture }"
    :aria-hidden="texture ? undefined : true"
    :role="texture ? 'slider' : undefined"
    :aria-label="label"
    :tabindex="texture ? 0 : undefined"
    :aria-valuenow="texture ? Math.round(((angle % 360) + 360) % 360) : undefined"
    :aria-valuemax="texture ? 360 : undefined"
    :style="texture ? { '--pack-player_skin': 'url(' + texture + ')' } : {}"
    @pointerdown="start"
    @pointermove="rotate"
    @lostpointercapture="drag = undefined"
    @keydown.left.prevent="angle -= 15"
    @keydown.right.prevent="angle += 15"
    @keydown.home.prevent="angle = 0"
    @keydown.end.prevent="angle = 180"
  >
    <div
      class="model"
      :style="{
        transform: texture
          ? `scale(var(--zoom,1)) rotateX(-9deg) rotateY(${angle}deg)`
          : `scale(0.4625) rotateX(${pitch * 5}deg) rotateY(${yaw * 21}deg)`,
      }"
    >
      <div
        v-for="(part, i) in parts"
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
.turntable {
  position: relative;
  inset: auto;
  width: 100%;
  height: 100%;
  cursor: grab;
  touch-action: pan-y;
  pointer-events: auto;
  user-select: none;
}
.turntable:active {
  cursor: grabbing;
}
.model,
.part,
.skin-face {
  position: absolute;
  transform-style: preserve-3d;
}
.model {
  width: 64px;
  height: 128px;
  left: calc(50% - 32px);
  top: calc(50% - 64px);
  pointer-events: none;
}
.skin-face,
.skin-face::after {
  position: absolute;
  background: var(--pack-player_skin) no-repeat;
  background-size: 256px 256px;
  image-rendering: pixelated;
  backface-visibility: hidden;
}
.skin-face::after {
  content: '';
  inset: 0;
  background-position: var(--outer-uv);
  transform: var(--clothing);
}
.skin-face:nth-child(2),
.skin-face:nth-child(3) {
  filter: brightness(0.78);
}
.skin-face:nth-child(6) {
  filter: brightness(0.65);
}
</style>
