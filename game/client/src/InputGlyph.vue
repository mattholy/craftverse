<script setup lang="ts">
import { computed } from 'vue'
import { t } from './i18n'
import { layouts } from './padIcons'
import type { PadFamily } from './settings'
const props = defineProps<{ name: string; pad?: PadFamily }>()
const face = computed(() => (props.pad ? layouts[props.pad].indexOf(props.name) : -1))
const arrow = computed(() => ['↑', '→', '↓', '←'].indexOf(props.name))
</script>
<template>
  <svg
    v-if="name.startsWith('Mouse')"
    viewBox="0 0 16 20"
    role="img"
    :aria-label="
      t(
        name === 'Mouse0'
          ? 'guide.leftMouse'
          : name === 'Mouse1'
            ? 'settings.mouseMid'
            : 'guide.rightMouse',
      )
    "
  >
    <path fill="#161621" d="M4 0h8v2h2v2h1v12h-2v2h-2v2H5v-2H3v-2H1V4h1V2h2z" />
    <path fill="#dcdde3" d="M5 2h6v1h2v12h-2v2H5v-2H3V3h2z" />
    <path
      fill="#ffcb57"
      :d="name === 'Mouse0' ? 'M3 3h4v5H3z' : name === 'Mouse2' ? 'M9 3h4v5H9z' : ''"
    />
    <path fill="#303240" d="M7 1h2v7h5v2H2V8h5z" />
    <path v-if="name === 'Mouse1'" fill="#ffcb57" d="M7 2h2v6H7z" />
  </svg>
  <svg
    v-else-if="name === 'dpad' || (pad && arrow >= 0)"
    viewBox="0 0 20 20"
    :aria-label="name"
    role="img"
  >
    <path fill="#e7e7ee" stroke="#151621" stroke-width="2" d="M7 1h6v6h6v6h-6v6H7v-6H1V7h6z" />
    <path
      v-if="arrow >= 0"
      :transform="'rotate(' + arrow * 90 + ' 10 10)'"
      fill="#ffbd39"
      d="M8 2h4v5H8z"
    />
    <path fill="#757683" d="M8 8h4v4H8z" />
  </svg>
  <kbd v-else-if="face >= 0 && face < 4" class="face" :data-pad="pad" :data-key="name">
    <b v-if="pad !== 'playstation'">{{ name }}</b>
    <template v-else>
      <svg viewBox="0 0 20 20" aria-hidden="true">
        <circle cx="10" cy="10" r="9" fill="#25263a" stroke="#10111a" />
        <g fill="none" stroke-width="1.9">
          <path v-if="face === 0" stroke="#96c8ff" d="M6 6l8 8m-8 0 8-8" />
          <circle v-else-if="face === 1" stroke="#ff918d" cx="10" cy="10" r="5.2" />
          <path v-else-if="face === 2" stroke="#ffa4d3" d="M5.5 5.5h9v9h-9z" />
          <path v-else stroke="#7eead0" d="M10 5l5 9H5z" />
        </g></svg
      ><span class="symbol">{{ name }}</span></template
    >
  </kbd>
  <kbd
    v-else
    :class="{
      pad: !!pad,
      stick: pad && ['LS', 'RS', 'L3', 'R3'].includes(name),
      trigger: pad && ['LT', 'RT', 'L2', 'R2', 'ZL', 'ZR'].includes(name),
    }"
    :data-key="name"
    :data-pad="pad"
    >{{ name }}</kbd
  >
</template>
<style scoped>
svg {
  width: 1.6em;
  height: 1.65em;
}
kbd {
  box-sizing: border-box;
  min-width: 1.65em;
  padding: 0 0.3em 0.1em;
  line-height: 1.4;
  text-align: center;
  font: bold 1em/1.4 monospace;
  text-shadow: none;
  color: #181922;
  background: #e9e9f1;
  border: 1px solid #14141b;
  box-shadow:
    inset 1px 1px white,
    inset -1px -3px #9b9ca5;
}
.pad {
  border-radius: 0.35em 0.35em 0.1em 0.1em;
}
.stick,
.face b {
  border-radius: 50%;
}
.face {
  display: inline-flex;
  align-items: center;
  gap: 0.16em;
  color: white;
  background: none;
  padding: 0;
  border: 0;
  box-shadow: none;
}
.face b {
  display: grid;
  place-items: center;
  width: 1.5em;
  height: 1.5em;
  color: #171725;
  border: 1px solid #10111a;
  box-shadow: inset 0 -2px #15162745;
}
.face[data-pad='switch'] b {
  color: #fff;
  background: #30303c;
  box-shadow:
    inset 0 -2px #12131b,
    inset 0 1px #626470;
}
.symbol {
  position: absolute;
  clip-path: inset(50%);
}
.face[data-pad='xbox'][data-key='A'] b {
  background: #92efab;
}
.face[data-pad='xbox'][data-key='B'] b {
  background: #ff9f93;
}
.face[data-pad='xbox'][data-key='X'] b {
  background: #95caff;
}
.face[data-pad='xbox'][data-key='Y'] b {
  background: #ffdb78;
}

.trigger {
  border-radius: 0.55em 0.55em 0.1em 0.1em;
}
.stick {
  background: #424457;
  color: white;
  box-shadow: inset 0 0 0 2px #a3a5b0;
}
</style>
