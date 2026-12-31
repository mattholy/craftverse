<script setup lang="ts">
import { t } from './i18n'
import type { View } from './ui/host'
defineProps<{ values: NonNullable<View['vitals']> }>()
// All meters use the actual maximum supplied by the current game's rules.
const shapes = {
  health: 'M1 1H4V2H5V1H8V2H9V5H8V6H7V7H6V8H5V9H4V8H3V7H2V6H1V5H0V2H1Z',
  hunger: 'M4 0H8V1H9V5H8V6H5V7H3V9H0V6H2V4H3V1H4Z',
  air: 'M2 0H7V1H8V2H9V7H8V8H7V9H2V8H1V7H0V2H1Z',
  stamina: 'M1 3H4V0H8V3H6V4H8V5H6V7H4V9H2V6H3V5H1Z',
}
function sprite(meter: string, value: number, max: number, index: number) {
  const amount = (value / max) * 10 - (index - 1)
  const part = amount >= 1 ? 'full' : amount > 0 ? 'half' : 'empty'
  const base = 'var(--pack-' + meter + '_'
  return base + part + '),' + base + 'empty)'
}
</script>
<template>
  <aside class="vitals" :aria-label="t('survival.status')">
    <template v-for="(value, k) in values" :key="k">
      <label v-if="value" :class="[k, { full: value[0] === value[1] }]">
        <span class="sr"
          >{{ t(`survival.${k}`) }} <meter :value="value[0]" :max="value[1]"></meter
          >{{ value[0] }} / {{ value[1] }}</span
        >
        <template v-for="n in 10" :key="n">
          <i
            v-if="k !== 'stamina'"
            aria-hidden="true"
            :style="{ backgroundImage: sprite(k, value[0], value[1], n) }"
          ></i>
          <svg viewBox="-1 -1 11 11" aria-hidden="true" shape-rendering="crispEdges">
            <path :d="shapes[k]" fill="#322933" stroke="#14131a" stroke-width="2" />
            <g
              :style="{
                clipPath:
                  'inset(0 ' +
                  Math.min(100, Math.max(0, (n - (value[0] / value[1]) * 10) * 100)) +
                  '% 0 0)',
              }"
            >
              <path :d="shapes[k]" fill="currentColor" />
              <path d="M2 2h2v1H3v1H2Z" fill="white" opacity=".8" />
            </g>
          </svg>
        </template>
      </label>
    </template>
    <slot />
  </aside>
</template>
<style scoped>
.vitals {
  position: fixed;
  bottom: calc(var(--slot) + 15px);
  left: 50%;
  transform: translateX(-50%);
  width: calc(9 * var(--slot));
  display: grid;
  grid-template-columns: 1fr 1fr;
  gap: 2px 10%;
  pointer-events: none;
  text-align: center;
  text-shadow: 2px 2px #111;
}
label {
  display: flex;
  min-width: 0;
}
.sr {
  position: absolute;
  clip-path: inset(100%);
  width: 1px;
  height: 1px;
  overflow: hidden;
}
.vitals i {
  display: var(--pack-icon-display, none);
  width: 10%;
  aspect-ratio: 1;
  background-size: 100% 100%;
  image-rendering: pixelated;
}
.vitals i + svg {
  display: var(--pack-shape-display, block);
}
svg {
  width: 10%;
}
.health {
  grid-column: 1;
  grid-row: 2;
  color: #f44751;
}
.hunger {
  grid-column: 2;
  grid-row: 2;
  color: #ee9843;
  flex-direction: row-reverse;
}
.air.full {
  display: none;
}
.air {
  grid-column: 2;
  grid-row: 1;
  color: #66daff;
  flex-direction: row-reverse;
}
.stamina {
  grid-column: 1;
  grid-row: 1;
  color: #ffe96d;
}
.vitals :slotted(small) {
  grid-column: 1/-1;
  color: #b6ff66;
  font: bold 13px/16px monospace;
}
</style>
