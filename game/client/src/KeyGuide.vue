<script setup lang="ts">
import { computed } from 'vue'
import { keyName, t } from './i18n'
import InputGlyph from './InputGlyph.vue'
import { usePadIcons } from './padIcons'
import { directions, type Settings } from './settings'

const props = defineProps<{
  settings: Settings
  menu?: boolean
  inventory?: boolean
  catalog?: boolean
  pad?: boolean
  guest?: boolean
  locked?: boolean
  creative?: boolean
  flying?: boolean
}>()
const { family, padNames, padName } = usePadIcons(() => props.settings)
const rows = computed(() => {
  const { settings: s, menu, pad, guest, locked, flying, creative } = props
  const hints: { action: string; keys: string[] }[] = []
  const add = (action: string, ...keys: string[]) => hints.push({ action, keys })
  const names = padNames.value
  const confirm = names[s.confirm]!
  if (props.catalog) {
    add(t('guide.navigate'), 'dpad')
    add(t('guide.tab'), names[4]!, names[5]!)
    add(t('guide.slot'), names[6]!, names[7]!)
    add(t('guide.confirm'), confirm)
    add(t('guide.stack'), names[3]!)
    add(t('guide.back'), names[1 - s.confirm]!)
    return hints
  }
  if (props.inventory) {
    add(t('guide.navigate'), 'dpad')
    add(t('guide.pickPlace'), confirm)
    add(t('guide.split'), names[2]!)
    add(t('guide.transfer'), names[3]!)
    add(t('guide.back'), names[1 - s.confirm]!)
    return hints
  }
  if (menu) {
    add(t('guide.navigate'), pad ? 'dpad' : 'Tab')
    add(t('guide.confirm'), pad ? confirm : 'Enter')
    if (pad) add(t('guide.back'), names[1 - s.confirm]!)
    return hints
  }
  if (guest) add(t('guide.drag'), 'Mouse0')
  else if (pad) add(t('guide.look'), 'RS')
  else if (!locked) add(t('guide.capture'), 'Mouse0')
  add(t('guide.move'), ...(pad ? ['LS'] : directions.map((k) => keyName(s[k]))))
  if (!flying) add(t('guide.sprint'), pad ? padName('sprint') : keyName(s.sprint))
  add(t(flying ? 'guide.descend' : 'guide.crouch'), pad ? padName('crouch') : keyName(s.crouch))
  add(t(flying ? 'guide.ascend' : 'guide.jump'), pad ? padName('jump') : keyName(s.jump))
  if (!flying && (!pad || s.padBindings.crawl >= 0))
    add(t('guide.crawl'), pad ? padName('crawl') : keyName(s.crawl))
  if (creative) add(t('guide.doubleJump'), pad ? padName('jump') : keyName(s.jump))
  if (!guest) {
    const [dig, place] = pad
      ? [padName('dig'), padName('place')]
      : s.mouse
        ? ['Mouse2', 'Mouse0']
        : ['Mouse0', 'Mouse2']
    add(t('guide.dig'), dig!)
    add(t('guide.place'), place!)
    add(t('guide.bag'), pad ? padName('inventory') : keyName(s.inventory))
    if (pad) {
      add(t('guide.craft'), padName('craft'))
      for (const action of ['perspective', 'drop', 'emote', 'chat'] as const)
        if (s.padBindings[action] >= 0) add(t(`padActions.${action}`), padName(action))
    }
  }
  add(t('guide.menu'), pad ? names[9]! : 'Esc')
  return hints
})
</script>
<template>
  <aside class="key-guide" :class="{ menu, pad, guest }" :aria-label="t('guide.title')">
    <span v-for="row in rows" :key="row.action" class="hint-row">
      <InputGlyph v-for="key in row.keys" :key="key" :name="key" :pad="pad ? family : undefined" />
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
@media (max-width: 960px) {
  .key-guide:not(.menu, .guest) {
    bottom: min(22vh, 134px);
    right: 6px;
    font-size: 11px;
    gap: 1px;
  }
}
.key-guide.pad:not(.menu) {
  flex-wrap: wrap-reverse;
  max-height: 76vh;
}
@media (max-height: 485px) {
  .key-guide:not(.menu, .guest) {
    flex-flow: column-reverse wrap-reverse;
    max-height: 70vh;
  }
}
</style>
