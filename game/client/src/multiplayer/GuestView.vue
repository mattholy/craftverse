<script setup lang="ts">
import { computed, watch, watchEffect, onMounted, onUnmounted, ref, shallowRef } from 'vue'
import GameDialog from '../GameDialog.vue'
import KeyGuide from '../KeyGuide.vue'
import BlockPanel from '../BlockPanel.vue'
import { binding, preferences, directions, shortcuts } from '../settings'
import type { Recipe, Stack } from '../ui/host'
import { guestIcons } from './guestIcons'
import { view } from './view'
import { t } from '../i18n'
import type { Replica } from './replica'
const { game } = defineProps<{ game: Replica }>()
const { pose, panel, pending, selected, creative, palette, placed, digging } = game
const icons = shallowRef<Record<string, string>>({})
const ui = { name: (id: string) => game.name?.(id) ?? t('bag.unknown', { id }) }
const chosen = shallowRef<Recipe>()
const target = computed(() => game.checksum.value !== undefined && pose.value?.target.length === 6)
function description(slot: Stack | null | undefined) {
  if (!slot) return t('bag.empty')
  const params = { name: ui.name(slot.item), count: slot.count }
  return slot.durability === undefined
    ? t('bag.stack', params)
    : t('bag.tool', { ...params, value: slot.durability })
}
const hotbar = computed(() =>
  Array.from({ length: 9 }, (_, i) => {
    const slot = game.bag.value[i]
    const label = t('bag.slot', { group: t('play.bar'), index: i + 1, item: description(slot) })
    return { slot, label }
  }),
)
function choose(recipe: Recipe) {
  if (pending.value) return
  if (recipe.available) game.operate({ recipe: recipe.id })
  else chosen.value = recipe
}
watch(
  () => panel.value?.revision,
  () => (chosen.value = undefined),
)
// The multiplayer page has other live controls (gifts, travel, disconnect).
// Keep them inert until the host has returned the cursor and closed the panel.
const vModal = {
  mounted(dialog: HTMLDialogElement) {
    keys.clear()
    dialog.showModal()
  },
  beforeUnmount(dialog: HTMLDialogElement) {
    dialog.close()
  },
}
function panelKey(e: KeyboardEvent) {
  const typing = e.target instanceof HTMLInputElement
  if (typing && e.code === 'Enter') e.preventDefault()
  if (e.code !== 'Escape' && (typing || e.code !== settings.inventory)) return
  e.preventDefault()
  if (!e.repeat) game.closePanel()
}
const horizon = computed(() =>
  game.far.value.reduce(
    (hash, tile) => tile.reduce((h, n) => (Math.imul(h, 31) + n) >>> 0, hash),
    0,
  ),
)
const settings = preferences()
const movement = [
  ...directions.map((k) => settings[k]),
  settings.jump,
  settings.sprint,
  settings.crouch,
  settings.crawl,
]
const keys = new Set<string>()
const paused = ref(false)
function holdDig(e: PointerEvent) {
  if (creative.value || !e.isPrimary || e.button !== 0) return
  const button = e.currentTarget as HTMLButtonElement
  button.setPointerCapture(e.pointerId)
  game.startDig()
}
function pause() {
  game.stopDig()
  keys.clear()
  paused.value = true
}
function loseFocus() {
  game.stopDig()
  if (screen.value && screen.value === document.activeElement) pause()
}
function visibility() {
  if (document.hidden) loseFocus()
}
const screen = ref<HTMLCanvasElement>()
let draw: ReturnType<typeof view> | undefined
watchEffect(() => {
  if (!screen.value || !pose.value) return
  draw ??= view(screen.value)
  draw(game)
})
let timer = 0
function key(e: KeyboardEvent) {
  if (e.type === 'keydown' && pose.value?.build && !e.repeat) {
    if (shortcuts[e.code] === 'use') {
      e.preventDefault()
      game.openPanel()
      return
    }
    if (!creative.value && /^Digit[1-9]$/.test(e.code)) {
      e.preventDefault()
      selected.value = Number(e.code[5]) - 1
      return
    }
  }
  if (!movement.includes(binding(e.code))) return
  e.preventDefault()
  if (e.code === settings.crawl) {
    if (e.type === 'keydown' && !e.repeat) {
      if (!keys.delete(e.code)) keys.add(e.code)
    }
  } else if (e.type === 'keydown') {
    if ([settings.jump, settings.sprint, settings.crouch].includes(binding(e.code)))
      keys.delete(settings.crawl)
    keys.add(e.code)
  } else keys.delete(e.code)
}
function wheel(e: WheelEvent) {
  if (document.activeElement !== screen.value || !pose.value?.build || !e.deltaY || e.ctrlKey)
    return
  e.preventDefault()
  const direction = Math.sign(e.deltaY)
  if (!creative.value) selected.value = (selected.value + 9 + direction) % 9
  else if (palette.value.length) {
    const items = palette.value
    placed.value = items[(items.indexOf(placed.value) + items.length + direction) % items.length]!
  }
}
function turn(e: PointerEvent) {
  if (e.buttons !== 1) return
  game.turn(e)
}
onMounted(() => {
  void guestIcons().then((items) => (icons.value = items))
  window.addEventListener('blur', loseFocus)
  document.addEventListener('visibilitychange', visibility)
  timer = window.setInterval(() => game.move(keys, performance.now(), settings), 50)
})
onUnmounted(() => {
  game.stopDig()
  window.removeEventListener('blur', loseFocus)
  document.removeEventListener('visibilitychange', visibility)
  clearInterval(timer)
})
</script>
<template>
  <section
    v-if="pose"
    class="replica"
    :data-sum="game.checksum.value"
    :data-last="pose.last"
    :data-peers="pose.peers.length"
    :data-horizon="horizon"
    :data-far="game.far.value.length"
    :data-scope="pose.scope"
    :data-eye="pose.eye.join(',')"
    :data-tick="pose.tick"
    :data-mining="pose.mining ?? 0"
    :data-target="pose.target.join(',')"
    :data-pending="pending"
  >
    <div class="viewport">
      <canvas
        width="864"
        height="486"
        :data-tiles="game.tiles.value.size"
        ref="screen"
        tabindex="0"
        :aria-label="t('online.presence')"
        @pointermove="turn"
        @contextmenu.prevent="game.openPanel()"
        @wheel="wheel"
        @keydown.esc.stop.prevent="pause"
        @keydown="key"
        @keyup="key"
        @blur="keys.clear()"
      />
      <KeyGuide v-if="settings.guide && !paused && !panel" guest :settings="settings" />
    </div>
    <GameDialog
      v-if="paused"
      :title="t('settings.pauseTitle')"
      :back="t('settings.resume')"
      @close="paused = false"
    />
    <p>{{ pose.scope }} · {{ pose.eye.map((n) => n.toFixed(1)).join(' / ') }}</p>
    <small>{{ t('online.presence') }}</small>
    <p class="network" :data-loss="game.metrics.value.loss">
      {{ t('online.metrics', game.metrics.value) }}
    </p>
    <small v-if="game.kiln.value">{{ t('online.kiln', { progress: game.kiln.value }) }}</small>
    <p>{{ t(pose.build ? 'online.member' : 'online.visitor') }}</p>
    <div v-if="pose.build" class="actions">
      <button type="button" :disabled="pending" @click="game.order('strike')">
        {{ t('online.strike') }}
      </button>
      <button
        type="button"
        data-dig
        :disabled="(pending && !digging) || !target"
        :aria-pressed="creative ? undefined : !!digging"
        @pointerdown="holdDig"
        @lostpointercapture="game.stopDig()"
        @pointerup="game.stopDig()"
        @pointercancel="game.stopDig()"
        @blur="game.stopDig()"
        @keydown.space.enter="!$event.repeat && game.startDig()"
        @keyup.space.enter="game.stopDig()"
        @click="creative && game.edit(false)"
      >
        {{ creative ? t('online.dig') : t('online.holdDig') }}
      </button>
      <button type="button" :disabled="pending || !target" @click="game.edit(true)">
        {{ t('online.place') }}
      </button>
      <button
        type="button"
        data-use
        :disabled="pending || game.checksum.value === undefined || game.useTarget?.length !== 6"
        @click="game.openPanel()"
      >
        {{ t('online.use') }}
      </button>
      <button
        type="button"
        v-for="d in game.travel.value"
        :key="d"
        :disabled="pending || d === pose.scope"
        @click="game.order({ game: { travel: d } })"
      >
        {{ d }}
      </button>
    </div>
    <div v-if="pose.build && !creative" class="hotbar" role="group" :aria-label="t('play.bar')">
      <button
        v-for="({ slot, label }, i) in hotbar"
        type="button"
        class="cell"
        :key="i"
        :data-hotbar="i"
        :data-item="slot?.item"
        :data-count="slot?.count"
        :aria-label="label"
        :title="label"
        :aria-pressed="selected === i"
        @click="selected = i"
      >
        <i v-if="slot && icons[slot.item]" :style="{ backgroundImage: icons[slot.item] }"></i>
        <span v-else>{{ slot ? ui.name(slot.item).slice(0, 2) : i + 1 }}</span>
        <b v-if="slot && slot.count > 1">{{ slot.count }}</b>
      </button>
    </div>
    <small v-if="pose.build && !creative">{{ description(game.bag.value[selected]) }}</small>
    <select
      v-else-if="pose.build && palette.length"
      v-model="placed"
      :aria-label="t('online.place')"
    >
      <option v-for="item in palette" :key="item" :value="item">{{ ui.name(item) }}</option>
    </select>
    <small v-if="digging">{{ t('survival.mining', { percent: pose.mining ?? 0 }) }}</small>
    <small
      class="receipt"
      :data-result="game.receipt.value"
      v-else-if="game.receipt.value && game.receipt.value !== 'working'"
      >{{ t(game.receipt.value === 'ok' ? 'online.changed' : 'online.rejected') }}</small
    >
    <p class="bag">
      {{ game.bag.value.filter(Boolean).map(description).join(' · ') }}
    </p>
    <dialog
      v-if="panel && pose.build"
      v-modal
      class="guest-device"
      :aria-label="t(`blockPanel.${panel.kind}`)"
      :aria-busy="pending"
      @cancel.prevent="game.closePanel()"
      @keydown.stop="panelKey"
    >
      <BlockPanel
        :view="panel"
        :ui="ui"
        :icons="icons"
        :recipes="panel.recipes"
        :chosen="chosen"
        :rejected="!!game.receipt.value && game.receipt.value !== 'ok'"
        @choose="choose"
        @operate="game.operate($event)"
        @close="game.closePanel()"
      />
    </dialog>
  </section>
</template>
<style scoped>
.viewport {
  position: relative;
}
.viewport::after {
  content: '';
  position: absolute;
  pointer-events: none;
  left: 50%;
  top: 50%;
  width: 12px;
  height: 12px;
  transform: translate(-50%, -50%);
  background:
    linear-gradient(white, white) center/2px 100% no-repeat,
    linear-gradient(white, white) center/100% 2px no-repeat;
  mix-blend-mode: difference;
}
canvas {
  position: static;
  height: auto;
  display: block;
  width: 100%;
  aspect-ratio: 16/9;
  background: #85bad7;
  cursor: crosshair;
}
canvas:focus {
  outline: 2px solid #ffd467;
}
.actions {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  justify-content: center;
}
.hotbar {
  display: grid;
  grid-template-columns: repeat(9, 1fr);
  max-width: 396px;
  margin: 8px auto;
}
.hotbar button {
  position: relative;
  min-width: 0;
  aspect-ratio: 1;
  padding: 3px;
  font-size: 13px;
  background: #54545a;
  border: 2px solid #c6c6c6;
  box-shadow:
    inset 2px 2px #29292b,
    inset -2px -2px #999;
}
.hotbar [aria-pressed='true'] {
  outline: 3px solid white;
  z-index: 1;
}
html[data-local-pack] .hotbar .cell {
  background: transparent;
  border-color: transparent;
  box-shadow: none;
  outline: none;
}
html[data-local-pack] .hotbar .cell[aria-pressed='true']::before {
  content: '';
  position: absolute;
  inset: -15%;
  background: var(--pack-selected) center / 100% 100% no-repeat;
}
.hotbar button:focus-visible {
  border-color: #ffd467 !important;
}
.hotbar i {
  display: block;
  width: 100%;
  height: 100%;
  background: center/contain no-repeat;
}
.hotbar b {
  position: absolute;
  bottom: 2px;
  right: 3px;
}
.guest-device {
  --panel-width: 176px;
  width: var(--panel-width);
  max-width: none;
  max-height: none;
  box-sizing: border-box;
  padding: 0;
  border: 0;
  overflow: visible;
  background: transparent;
  zoom: min(
    3,
    calc(tan(atan2(94dvw, var(--panel-width))) / var(--menu-scale)),
    calc(tan(atan2(95dvh, var(--panel-height, 166px))) / var(--menu-scale))
  );
}
.guest-device:has(.six-rows) {
  --panel-height: 220px;
}
.guest-device:has(.recipe-book) {
  --panel-width: 358px;
  padding-left: 182px;
}
/* The multiplayer menu's minimum button height would overlap the next
   row of 18px slots, including the one directly below the close button. */
.guest-device :deep(button) {
  min-height: 0;
}
.guest-device::backdrop {
  background: #0009;
}
.bag {
  overflow-wrap: anywhere;
  font-size: 13px;
}
p {
  margin: 4px;
}
</style>
