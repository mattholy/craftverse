<script setup lang="ts">
import { computed } from 'vue'
import { keyName, t } from './i18n'
import { directions, type Settings } from './settings'

const props = defineProps<{
  settings: Settings
  menu?: boolean
  pad?: boolean
  guest?: boolean
  locked?: boolean
  creative?: boolean
  flying?: boolean
}>()
const faces = ['A / ×', 'B / ○', 'X / □', 'Y / △']
const rows = computed(() => {
  const { settings: s, menu, pad, guest, locked, flying, creative } = props
  const hints: { action: string; keys: string[] }[] = []
  const add = (action: string, ...keys: string[]) => hints.push({ action, keys })
  const confirm = faces[s.confirm]!
  if (menu) {
    add(t('guide.navigate'), pad ? 'dpad' : 'Tab')
    add(t('guide.confirm'), pad ? confirm : 'Enter')
    if (pad) add(t('guide.back'), faces[1 - s.confirm]!)
    return hints
  }
  if (guest) add(t('guide.drag'), 'Mouse0')
  else if (pad) add(t('guide.look'), 'RS')
  else if (!locked) add(t('guide.capture'), 'Mouse0')
  add(t('guide.move'), ...(pad ? ['LS'] : directions.map((k) => keyName(s[k]))))
  if (!pad && !flying) add(t('guide.sprint'), keyName(s.sprint))
  add(t(flying ? 'guide.descend' : 'guide.crouch'), pad ? 'L3' : keyName(s.crouch))
  add(t(flying ? 'guide.ascend' : 'guide.jump'), pad ? confirm : keyName(s.jump))
  if (creative) add(t('guide.flight'), pad ? faces[3]! : keyName(s.jump) + ' ×2')
  if (!guest) {
    const [dig, place] = pad
      ? s.swap
        ? ['LT', 'RT']
        : ['RT', 'LT']
      : s.mouse
        ? ['Mouse2', 'Mouse0']
        : ['Mouse0', 'Mouse2']
    add(t('guide.dig'), dig!)
    add(t('guide.place'), place!)
    add(t('guide.bag'), pad ? faces[2]! : keyName(s.inventory))
  }
  add(t('guide.menu'), pad ? '☰' : 'Esc')
  return hints
})
</script>
<template>
  <aside class="key-guide" :class="{ menu, pad, guest }" :aria-label="t('guide.title')">
    <span v-for="row in rows" :key="row.action" class="hint-row">
      <template v-for="key in row.keys" :key="key">
        <svg
          v-if="key.startsWith('Mouse')"
          viewBox="0 0 16 20"
          role="img"
          :aria-label="t(key === 'Mouse0' ? 'guide.leftMouse' : 'guide.rightMouse')"
        >
          <path fill="#161621" d="M4 0h8v2h2v2h1v12h-2v2h-2v2H5v-2H3v-2H1V4h1V2h2z" />
          <path fill="#dcdde3" d="M5 2h6v1h2v12h-2v2H5v-2H3V3h2z" />
          <path fill="#ffcb57" :d="key === 'Mouse0' ? 'M3 3h4v5H3z' : 'M9 3h4v5H9z'" />
          <path fill="#303240" d="M7 1h2v7h5v2H2V8h5z" />
        </svg>
        <svg v-else-if="key === 'dpad'" viewBox="0 0 20 20" aria-hidden="true">
          <path
            fill="#e7e7ee"
            stroke="#151621"
            stroke-width="2"
            d="M7 1h6v6h6v6h-6v6H7v-6H1V7h6z"
          />
          <path fill="#757683" d="M8 8h4v4H8z" />
        </svg>
        <kbd
          v-else
          :class="{ face: faces.includes(key), stick: ['LS', 'RS', 'L3'].includes(key) }"
          :data-key="key"
          >{{ key }}</kbd
        >
      </template>
      <span>{{ row.action }}</span>
    </span>
  </aside>
</template>
<style scoped>
.key-guide {
  display: flex;
  flex-direction: column;
  align-items: flex-end;
  gap: 3px;
  pointer-events: none;
  user-select: none;
  color: white;
  font:
    bold clamp(12px, 1.55vh, 17px)/1.3 system-ui,
    sans-serif;
  text-shadow: 1px 2px #11121c;
}
.key-guide:not(.menu) {
  position: fixed;
  right: 12px;
  bottom: 12px;
}
.key-guide.menu {
  flex-flow: row wrap;
  gap: 0.65em;
  justify-content: flex-end;
  font-size: 14px;
}
.key-guide.guest {
  position: absolute;
  font-size: 11px;
  right: 5px;
  bottom: 5px;
}
.hint-row {
  display: flex;
  align-items: center;
  gap: 3px;
  white-space: nowrap;
  background: #0d0e1c99;
  padding: 0.2em 0.5em 0.2em 0.25em;
}
.hint-row span {
  margin-left: 0.3em;
}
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
.pad kbd {
  border-radius: 0.35em 0.35em 0.1em 0.1em;
}
.pad .stick,
.pad .face {
  border-radius: 2em;
}
.face[data-key^='A'] {
  background: #92efab;
}
.face[data-key^='B'] {
  background: #ff9f93;
}
.face[data-key^='X'] {
  background: #95caff;
}
.face[data-key^='Y'] {
  background: #ffdb78;
}
@media (max-width: 960px) {
  .key-guide:not(.menu, .guest) {
    bottom: min(22vh, 134px);
    right: 6px;
    font-size: 11px;
    gap: 1px;
  }
}
@media (max-height: 485px) {
  .key-guide:not(.menu, .guest) {
    flex-flow: column-reverse wrap-reverse;
    max-height: 70vh;
  }
}
</style>
