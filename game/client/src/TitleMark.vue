<script setup lang="ts">
import { t } from './i18n'
// Original block lettering on a 9 × 12 grid.
const glyphs = {
  C: 'M2 0H9V3H3V9H9V12H2V11H0V1H2Z',
  R: 'M0 0H8V1H9V7H7V8H8V9H9V12H6V10H5V8H3V12H0ZM3 3V5H6V3Z',
  A: 'M0 12V2H1V1H2V0H7V1H8V2H9V12H6V8H3V12ZM3 3V5H6V3Z',
  F: 'M0 0H9V3H3V5H8V8H3V12H0Z',
  T: 'M0 0H9V3H6V12H3V3H0Z',
  V: 'M0 0H3V6H4V8H5V6H6V0H9V7H8V9H7V11H6V12H3V11H2V9H1V7H0Z',
  E: 'M0 0H9V3H3V5H8V7H3V9H9V12H0Z',
  S: 'M1 0H9V3H3V5H8V6H9V11H8V12H0V9H6V8H1V7H0V1H1Z',
}
const letters = [...'CRAFTVERSE'].map((c) => glyphs[c as keyof typeof glyphs])
</script>
<template>
  <h1 :aria-label="t('app.name')">
    <svg aria-hidden="true" viewBox="-2 -2 103 19">
      <defs>
        <linearGradient id="ivory" x2="0" y2="1">
          <stop stop-color="#fffef0" />
          <stop offset=".51" stop-color="#fff0c2" />
          <stop offset=".52" stop-color="#f9dc9c" />
          <stop offset="1" stop-color="#e6b46b" />
        </linearGradient>
        <pattern id="chips" width="6" height="5" patternUnits="userSpaceOnUse">
          <path fill="#743324" opacity=".12" d="M1 1h1v1H1zM4 3h2v1H4z" />
        </pattern>
        <g id="type" fill-rule="evenodd">
          <path
            v-for="(path, i) in letters"
            :key="i"
            :d="path"
            :transform="'translate(' + i * 10 + ' 0)'"
          />
        </g>
      </defs>
      <use href="#type" stroke="#191827" stroke-width="2" y="2.6" />
      <use href="#type" stroke="#191827" stroke-width="2" />
      <use href="#type" y="2.3" fill="#6e3b38" />
      <use href="#type" y="1.35" fill="#a35c37" />
      <use href="#type" y=".55" fill="#ca793b" />
      <use href="#type" fill="url(#ivory)" />
      <use href="#type" fill="url(#chips)" />
    </svg>
    <span>{{ t('menu.splash') }}</span>
  </h1>
</template>
<style scoped>
h1 {
  width: min(70%, calc(258 * var(--unit)), 59dvh);
  margin: 0 auto;
  position: relative;
  padding-top: calc(5dvh / var(--scale));
  height: calc(28dvh / var(--scale));
  min-height: calc(72 * var(--unit));
}
span {
  position: absolute;
  top: calc(5dvh / var(--scale) + min(10dvh, 39 * var(--unit), 11vw));
  right: 0;
  transform: translate(30%, -50%) rotate(-19deg);
  color: #ffff55;
  text-shadow: 2px 2px #3f3f15;
  font: bold clamp(14px, 3vw, calc(12 * var(--unit))) monospace;
  white-space: nowrap;
}
svg {
  display: block;
  width: 100%;
}
</style>
