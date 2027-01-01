<script setup lang="ts">
import { computed, ref, nextTick, onMounted, onBeforeUnmount } from 'vue'
import { t } from './i18n'
import { moveInventoryFocus } from './inventoryFocus'
import type { UiHost } from './ui/host'

const props = defineProps<{
  ui: UiHost
  palette: readonly string[]
  icons: Record<string, string>
  colors: string[]
  hotbar: number[]
  active: number
  usingPad: boolean
}>()
const emit = defineEmits<{
  choose: [id: number, slot: number]
  bag: [item?: string]
  select: [slot: number]
}>()
const root = ref<HTMLElement>()
const search = ref<HTMLInputElement>()
const tab = ref(0)
const row = ref(0)
const query = ref('')
const cursor = ref<number>()
const pointer = ref<{ x: number; y: number }>()
const ids = new Map(props.palette.map((key, i) => [key, i]))
const all = Array.from(ids.values())
const groups = props.ui.tabs
  .map((group, index) => ({
    index: index < 5 ? index : index + 2,
    title: group.label,
    icon: ids.get(group.icon),
    sprite: group.sprite,
    items: group.items.flatMap((key) => (ids.has(key) ? [ids.get(key)!] : [])),
  }))
  .filter((group) => group.items.length)
const navIcon = (key: 'all' | 'search' | 'personal') =>
  ids.get(props.ui.catalogIcons[key] ?? '') ?? all[0]
const tabs = [
  ...groups,
  { index: 5, title: () => t('bag.all'), items: all, icon: navIcon('all') },
  {
    index: 6,
    title: () => t('play.search'),
    items: all,
    icon: navIcon('search'),
    sprite: 'compass',
  },
  { index: 13, title: () => t('bag.backpack'), items: [], icon: navIcon('personal') },
].sort((a, b) => a.index - b.index)
tab.value = tabs[0]!.index
const current = computed(() => tabs.find((entry) => entry.index === tab.value)!)
const label = (id: number) => (id < 0 ? t('bag.empty') : props.ui.name(props.palette[id]!))
const results = computed(() => {
  const filter = query.value.trim().toLowerCase()
  if (tab.value !== 6 || !filter) return current.value.items
  return all.filter((id) =>
    [props.palette[id]!, label(id)].some((text) => text.toLowerCase().includes(filter)),
  )
})
const limit = computed(() => Math.max(0, Math.ceil(results.value.length / 9) - 5))
const visible = computed(() => results.value.slice(row.value * 9, row.value * 9 + 45))
function icon(id?: number, sprite?: string) {
  if (id === undefined || id < 0) return
  const image = props.icons[props.palette[id]!]
  return {
    color: props.colors[id],
    backgroundImage: sprite && image ? `var(--pack-${sprite}, ${image})` : image,
  }
}
function position(index: number) {
  const col = index % 7
  const side = index < 7 ? 'top' : 'bottom'
  const state = tab.value === index ? 'selected' : 'unselected'
  return {
    left: col * 27 + (col >= 5 ? 7 : 0) + 'px',
    [side]: '-28px',
    backgroundImage: 'var(--pack-tab_' + side + '_' + state + '_' + (col + 1) + ')',
  }
}
function open(index: number) {
  if (index === 13) {
    emit('bag')
    return
  }
  tab.value = index
  query.value = ''
  row.value = 0
  if (index === 6) nextTick(() => search.value?.focus())
  else if (props.usingPad) focusChoice(0)
}
function scroll(by: number) {
  row.value = Math.min(limit.value, Math.max(0, row.value + by))
}
function focusChoice(index: number) {
  nextTick(() => root.value?.querySelectorAll<HTMLElement>('[data-choice]')[index]?.focus())
}
function pick(id: number, event: MouseEvent) {
  if (event.shiftKey || event.button === 1) emit('bag', props.palette[id])
  else if (!event.detail || props.usingPad) emit('choose', id, props.active)
  else cursor.value = cursor.value === id ? undefined : id
}
function swap(i: number) {
  if (props.usingPad) {
    emit('select', i)
    focusChoice(0)
    return
  }
  const old = props.hotbar[i]!
  emit('choose', cursor.value ?? -1, i)
  cursor.value = old >= 0 ? old : undefined
}
function shoulder(e: Event) {
  const button = (e as CustomEvent<number>).detail
  const step = button === 4 || button === 6 ? -1 : 1
  if (button === 6 || button === 7) {
    const count = props.hotbar.length
    emit('select', (props.active + step + count) % count)
  } else {
    // The final, personal tab opens via confirm and has no items to browse.
    const count = tabs.length - 1
    open(tabs[(tabs.indexOf(current.value) + step + count) % count]!.index)
  }
}
function key(e: KeyboardEvent) {
  if (!root.value || e.defaultPrevented || (e.repeat && e.code.startsWith('Digit'))) return
  const button =
    root.value.querySelector<HTMLElement>('[data-choice]:hover,[data-bar]:hover') ??
    (e.target as HTMLElement)
  const choice = button.dataset?.choice
  const slot = button.dataset?.bar
  if (
    e.target === search.value &&
    e.isTrusted &&
    (choice === undefined || !/^Digit[1-9]$/.test(e.code))
  )
    return
  if (/^Digit[1-9]$/.test(e.code) && choice !== undefined) {
    emit('choose', Number(choice), Number(e.code.slice(-1)) - 1)
  } else if (e.code === 'KeyQ' && (slot !== undefined || cursor.value !== undefined)) {
    if (cursor.value !== undefined) cursor.value = undefined
    else emit('choose', -1, Number(slot))
  } else if (e.code === 'PageDown' || e.code === 'PageUp') {
    scroll(e.code === 'PageDown' ? 5 : -5)
  } else if (e.code.startsWith('Arrow')) {
    const focused = e.target as HTMLElement
    if (!root.value.contains(focused)) focusChoice(0)
    else {
      const index = Array.from(root.value.querySelectorAll<HTMLElement>('[data-choice]')).indexOf(
        focused,
      )
      const down = e.code === 'ArrowDown' && index >= 36 && row.value < limit.value
      const up = e.code === 'ArrowUp' && index >= 0 && index < 9 && row.value > 0
      if (down || up) {
        scroll(down ? 1 : -1)
        focusChoice(Math.min(index, visible.value.length - 1))
      } else moveInventoryFocus(root.value, focused, e.code)
    }
  } else return
  e.stopPropagation()
  e.preventDefault()
}
function track(e: MouseEvent) {
  pointer.value = { x: e.clientX, y: e.clientY }
}
onMounted(() => {
  // Leave the title clear until a pointer or navigation key targets a slot.
  if (props.usingPad) focusChoice(0)
  window.addEventListener('keydown', key)
  window.addEventListener('mousemove', track)
})
onBeforeUnmount(() => {
  window.removeEventListener('keydown', key)
  window.removeEventListener('mousemove', track)
})
</script>
<template>
  <div
    class="inventory creative-browser"
    :class="{ 'pad-input': usingPad }"
    @keydown="key"
    @cv-catalog="shoulder"
    ref="root"
    @wheel.prevent.stop="scroll(Math.sign($event.deltaY))"
    @dragstart.prevent
  >
    <button
      v-for="entry in tabs"
      :key="entry.index"
      class="cell tab"
      :class="{
        'top-tab': entry.index < 7,
        'bottom-tab': entry.index >= 7,
        'search-tab': entry.index === 6,
        'personal-tab': entry.index === 13,
        'all-tab': entry.index === 5,
      }"
      :style="position(entry.index)"
      :aria-label="entry.title()"
      :aria-pressed="tab === entry.index"
      :data-tip="entry.title()"
      @click="open(entry.index)"
    >
      <i :style="icon(entry.icon, 'sprite' in entry ? entry.sprite : undefined)"></i>
    </button>
    <div class="sheet" :class="{ finder: tab === 6 }">
      <h3>{{ current.title() }}</h3>
      <input
        v-if="tab === 6"
        ref="search"
        v-model="query"
        maxlength="128"
        :aria-label="t('play.search')"
        @input="row = 0"
      />
      <div class="choices">
        <button
          v-for="id in visible"
          :key="id"
          class="cell"
          :data-choice="id"
          :aria-label="label(id)"
          :data-tip="label(id)"
          @click="pick(id, $event)"
          @mousedown.middle.prevent="pick(id, $event)"
          @contextmenu.prevent="pick(id, $event)"
        >
          <i :style="icon(id)"></i><span>{{ label(id) }}</span>
        </button>
      </div>
      <div class="quickbar" role="group" :aria-label="t('play.bar')">
        <button
          v-for="(id, i) in hotbar"
          :key="i"
          class="cell"
          :data-bar="i"
          :aria-pressed="i === active"
          :aria-label="label(id)"
          :data-tip="label(id)"
          @click="swap(i)"
          @contextmenu.prevent="swap(i)"
        >
          <i v-if="id >= 0" :style="icon(id)"></i>
        </button>
      </div>
      <div class="track">
        <div
          class="thumb"
          :class="{ disabled: !limit }"
          :style="{ top: Math.round((73 * row) / (limit || 1)) + 'px' }"
        ></div>
        <input
          type="range"
          v-model.number="row"
          min="0"
          :max="limit"
          :disabled="!limit"
          :aria-label="t('bag.scroll')"
        />
      </div>
    </div>
    <Teleport to="body">
      <i
        class="picked"
        v-if="cursor !== undefined && pointer && !usingPad"
        :style="{ ...icon(cursor), left: pointer.x + 'px', top: pointer.y + 'px' }"
      ></i>
    </Teleport>
  </div>
</template>
<style scoped>
.creative-browser {
  position: relative;
  isolation: isolate;
  color: #404040;
  font: 9px/1 system-ui;
  image-rendering: pixelated;
}
.sheet {
  position: relative;
  color: #404040;
  width: 195px;
  height: 136px;
  background: var(--pack-sheet, none) left top/256px 256px no-repeat;
}
.finder {
  background-image: var(--pack-finder, none);
}
.creative-browser button.cell {
  all: unset;
  display: grid;
  place-items: center;
  position: relative;
  width: 18px;
  height: 18px;
  cursor: pointer;
  image-rendering: pixelated;
}
.creative-browser button.tab {
  position: absolute;
  width: 26px;
  height: 32px;
  background-size: 100% 100%;
  background-repeat: no-repeat;
}
/* All sprites overlap the sheet by four pixels. Only the active tab paints
   over its bevel. Hover raises the tooltip alone, leaving the seam intact. */
.creative-browser .tab[aria-pressed='true'] {
  z-index: 2;
}
.tab i {
  position: absolute;
  left: 5px;
}
.top-tab i {
  top: 9px;
}
.bottom-tab i {
  bottom: 9px;
}
.creative-browser.pad-input [data-bar][aria-pressed='true'] {
  box-shadow: inset 0 0 0 1px #493907;
}
.creative-browser.pad-input button.cell:focus,
.creative-browser button.cell:focus-visible {
  outline: 1px solid white;
  outline-offset: -2px;
}
h3 {
  position: absolute;
  top: 5px;
  left: 8px;
  margin: 0;
  font: inherit;
  font-weight: 300;
}
.sheet > input {
  all: unset;
  position: absolute;
  left: 83px;
  top: 4px;
  width: 87px;
  height: 11px;
  background: #b0b0b0;
  color: #fff;
  text-shadow: 1px 1px #444;
  cursor: text;
}
.choices,
.quickbar {
  display: grid;
  grid-template-columns: repeat(9, 18px);
  position: absolute;
  left: 8px;
  top: 17px;
  width: 162px;
  height: 90px;
  align-content: start;
}
.quickbar {
  top: 111px;
  height: 18px;
}
.sheet .cell:hover:after {
  content: '';
  position: absolute;
  inset: 1px;
  background: #fff7;
}
.cell span {
  position: absolute;
  width: 1px;
  height: 1px;
  overflow: hidden;
  clip-path: inset(50%);
}
.cell i,
.picked {
  display: block;
  width: 16px;
  height: 16px;
  background: center/contain no-repeat;
  image-rendering: pixelated;
  pointer-events: none;
}
.cell i:not([style*='background-image']),
.picked:not([style*='background-image']) {
  background:
    linear-gradient(30deg, #0004 32%, transparent 32%),
    linear-gradient(-30deg, #0006 32%, transparent 32%), currentColor;
  clip-path: polygon(50% 0, 94% 25%, 94% 75%, 50% 100%, 6% 75%, 6% 25%);
}
.picked {
  position: fixed;
  z-index: 100;
  transform: translate(-50%, -50%) scale(2);
}
.pad-input button[data-tip]:focus:before,
button[data-tip]:is(:hover, :focus-visible):before {
  content: attr(data-tip);
  position: absolute;
  background: #160f20f7;
  box-shadow: 0 0 0 1px #100010;
  border: 1px solid #39117d;
  white-space: nowrap;
  bottom: 100%;
  left: 70%;
  padding: 3px;
  color: white;
  text-shadow: 1px 1px #393039;
  z-index: 5;
  pointer-events: none;
}
.track {
  position: absolute;
  left: 175px;
  top: 18px;
  width: 12px;
  height: 88px;
}
.thumb {
  position: absolute;
  width: 12px;
  height: 15px;
  background: var(--pack-scroller, #ccc) center/contain no-repeat;
}
.thumb.disabled {
  background-image: var(--pack-scroller_disabled, none);
}
.track input {
  position: absolute;
  inset: 0;
  margin: 0;
  width: 100%;
  height: 100%;
  writing-mode: vertical-lr;
  opacity: 0;
  cursor: pointer;
}
.track:focus-within {
  outline: 1px solid white;
}
:global(html:not([data-local-pack]) .creative-browser .sheet),
:global(html:not([data-local-pack]) .creative-browser .tab) {
  background-color: #c6c6c6;
  box-shadow:
    inset 1px 1px #fff,
    inset -1px -1px #555,
    0 0 0 1px black;
}
:global(html:not([data-local-pack]) .creative-browser .tab[aria-pressed='false']) {
  background-color: #999;
}
:global(html:not([data-local-pack]) .creative-browser .tab[aria-pressed='true']) {
  box-shadow:
    inset 1px 0 white,
    inset -1px 0 #555,
    inset 0 var(--lip) var(--rim),
    1px 0 black,
    -1px 0 black,
    0 var(--lip-offset) black;
}
.top-tab {
  --lip: 1px;
  --lip-offset: -1px;
  --rim: white;
}
.bottom-tab {
  --lip: -1px;
  --lip-offset: 1px;
  --rim: #555;
}
:global(html:not([data-local-pack]) .creative-browser .choices),
:global(html:not([data-local-pack]) .creative-browser .quickbar) {
  background:
    linear-gradient(90deg, #373737 1px, transparent 1px 17px, white 17px),
    linear-gradient(#373737 1px, #8b8b8b 1px 17px, white 17px);
  background-size: 18px 18px;
}
:global(html:not([data-local-pack]) .creative-browser .track) {
  background: #888;
}
:global(html:not([data-local-pack]) .creative-browser .thumb) {
  background: #ccc;
  box-shadow:
    inset 1px 1px #fff,
    inset -1px -1px #555;
}
</style>
