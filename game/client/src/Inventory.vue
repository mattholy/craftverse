<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import RecipeBook from './RecipeBook.vue'
import KeyGuide from './KeyGuide.vue'
import type { Settings } from './settings'
import InventoryPlayer from './InventoryPlayer.vue'
import CreativeCatalog from './CreativeCatalog.vue'
import UiPanel from './ui/UiPanel.vue'
import type { UiHost, Stack, View, Recipe } from './ui/host'
import type { Group } from './ui/registry'
import type { Play } from './generated/gpu.js'
import { t } from './i18n'
import { moveInventoryFocus } from './inventoryFocus'

type SlotGroup = Group | 'armor' | 'offhand'
type Address = [SlotGroup, number]
const equipment = ['armor', 'offhand'] as const
const armorNames = ['armorHead', 'armorChest', 'armorLegs', 'armorFeet'] as const
const armorSprites = ['head', 'chest', 'legs', 'feet']
const props = defineProps<{
  host: Play
  ui: UiHost
  creative: boolean
  hotbar: number[]
  active: number
  colors: string[]
  icons: Record<string, string>
  palette: readonly string[]
  usingPad: boolean
  startPersonal?: boolean
  startCrafting?: boolean
  settings: Settings
}>()
const emit = defineEmits<{
  change: []
  close: []
  choose: [id: number, slot?: number]
  select: [slot: number]
}>()
const epoch = props.host.epoch()
const read = (): View => JSON.parse(props.host.inventory_view())
const view = shallowRef(read())
const life = computed(() => view.value.items.workshop.life)
const kiln = computed(() => view.value.items.workshop.kiln)
const groups = computed(() => ({
  backpack: view.value.items.backpack,
  armor: [
    life.value?.head ?? null,
    life.value?.gear ?? null,
    life.value?.legs ?? null,
    life.value?.feet ?? null,
  ],
  offhand: [life.value?.offhand ?? null],
  chest: view.value.items.workshop.chest,
  grid: view.value.items.workshop.grid,
  kiln: kiln.value.slots,
}))
const firstEquipped = computed(() => groups.value.armor.find((stack) => stack !== null))
const source = ref<Address>()
const held = computed(() => view.value.items.workshop.cursor)
const pointer = ref<{ x: number; y: number }>()
const drag = ref<{ slots: Address[]; right: boolean; fill: boolean; start: Address }>()
const listen = new AbortController()
const signal = listen.signal
onBeforeUnmount(() => listen.abort())
const blocked = ref(false)
const root = ref<HTMLElement>()
const query = ref('')
const panels = [...props.ui.registry.list('inventory'), ...props.ui.registry.list('container')]
// Only the standard personal layout fits the fixed slots in the pack atlas.
const survival = !props.creative && !!life.value && !props.ui.portable
const sheet =
  survival &&
  document.documentElement.hasAttribute('data-local-pack') &&
  groups.value.backpack.length === 36 &&
  groups.value.grid.length === 4 &&
  panels.length === 2 &&
  panels.some(
    (p) =>
      p.role === 'backpack' &&
      !p.replace &&
      p.children.length === 1 &&
      p.children[0]?.type === 'slots' &&
      p.children[0].columns === 9,
  ) &&
  panels.some(
    (p) =>
      p.role === 'grid' &&
      !p.replace &&
      p.children.length === 2 &&
      p.children[0]?.type === 'slots' &&
      p.children[0].columns === 2 &&
      p.children[1]?.type === 'button' &&
      p.children[1].name === 'craft',
  )
onBeforeUnmount(props.ui.attach({ read: () => view.value, describe: description, send: run }))
const name = props.ui.name
const bookOpen = ref(false)
const recipes = shallowRef<Recipe[]>([])
const ghost = shallowRef<Recipe>()
function refreshBook() {
  const response = props.host.command(epoch, '"recipe_book"')
  recipes.value = response.startsWith('[') ? JSON.parse(response) : []
}
function toggleBook() {
  bookOpen.value = !bookOpen.value
  ghost.value = undefined
  if (bookOpen.value) {
    refreshBook()
    if (props.usingPad)
      nextTick(() => {
        const recipe = root.value?.querySelector<HTMLElement>('.results button')
        const first = recipe ?? root.value?.querySelector<HTMLElement>('.grid [data-slot]')
        first?.focus()
      })
  }
}
function pickRecipe(recipe: Recipe) {
  if (recipe.available) run({ recipe: recipe.id })
  else if (!groups.value.grid.some(Boolean) || run('cleargrid')) ghost.value = recipe
}
const choices = computed(() =>
  props.palette
    .map((item, id) => ({ id, item, label: name(item) }))
    .filter(({ item, label }) =>
      [item, label].some((value) => value.toLowerCase().includes(query.value.trim().toLowerCase())),
    ),
)
function itemStyle(stack: Stack) {
  const i = props.palette.indexOf(stack.item)
  return { color: props.colors[i] ?? '#8cc9d6', backgroundImage: props.icons[stack.item] }
}
function description(stack: Stack | null) {
  if (!stack) return t('bag.empty')
  const params = { name: name(stack.item), count: stack.count }
  return stack.durability === undefined
    ? t('bag.stack', params)
    : t('bag.tool', { ...params, value: stack.durability })
}
const personal = ref(!!props.startPersonal && props.creative && !!props.ui.tabs.length)
function openBag(item?: string) {
  if (item && !run({ palette: item })) return
  personal.value = true
  nextTick(() => root.value?.querySelector<HTMLElement>('[data-slot]')?.focus())
}
function run(action: unknown) {
  blocked.value = props.host.command(epoch, JSON.stringify(action)) !== 'ok'
  if (blocked.value) return false
  view.value = read()
  ghost.value = undefined
  if (bookOpen.value) refreshBook()
  if (!held.value) source.value = undefined
  props.ui.updateCapacity(view.value.items.backpack)
  emit('change')
  // A successful craft, pickup or drop may remove or disable its own button.
  if (props.usingPad)
    nextTick(() => {
      if (root.value && !root.value.contains(document.activeElement))
        root.value
          .querySelector<HTMLElement>(action === 'craft' ? '.grid [data-slot]' : '[data-slot]')
          ?.focus()
    })
  return true
}
function settle() {
  if (survival && (held.value || groups.value.grid.some(Boolean)))
    return run({ close: source.value ?? null })
  return !held.value || run({ settle: source.value ?? null })
}
defineExpose({ settle })
function same(a: Address | undefined, b: Address) {
  return a?.[0] === b[0] && a[1] === b[1]
}
function activate(slot: Address, right = false, quick = false) {
  if (quick) return run({ quick: slot })
  const picking = !held.value
  if (run({ click: { slot, right } }) && picking && held.value) source.value = slot
}
function include(addr: Address) {
  const d = drag.value
  const item = held.value
  if (
    !d ||
    (addr[0] === 'armor' && view.value.armorSlot !== addr[1]) ||
    !item ||
    (!d.fill && d.slots.length >= item.count) ||
    d.slots.some((a) => same(a, addr))
  )
    return
  const other = groups.value[addr[0]][addr[1]]
  if (
    !other ||
    (item.item === other.item &&
      item.durability === other.durability &&
      other.count < view.value.cursorLimit)
  )
    d.slots.push(addr)
}
const preview = computed(() => {
  const d = drag.value
  const item = held.value
  const cells = new Map<string, Stack>()
  const capped = new Set<string>()
  let left = item?.count ?? 0
  if (d && item && (d.slots.length > 1 || (d.slots.length === 1 && !same(d.slots[0], d.start)))) {
    const limit = view.value.cursorLimit
    const share = d.right ? 1 : Math.floor(item.count / d.slots.length)
    for (const [group, i] of d.slots) {
      const old = groups.value[group][i]?.count ?? 0
      const count = d.fill ? limit : Math.min(old + share, limit)
      const key = group + i
      cells.set(key, { ...item, count })
      if (!d.fill) {
        left -= count - old
        if (count - old < share) capped.add(key)
      }
    }
  }
  return { cells, capped, left }
})
function displayed(group: SlotGroup) {
  if (!preview.value.cells.size) return groups.value[group]
  return groups.value[group].map((s, i) => preview.value.cells.get(group + i) ?? s)
}
let lastQuick: Address | undefined
function down(e: MouseEvent, addr: Address) {
  if (e.button === 1) {
    e.preventDefault()
    if (props.creative && run({ clone: addr }))
      drag.value = { start: addr, right: false, fill: true, slots: [] }
    return
  }
  if (e.shiftKey) {
    if (e.detail === 2 && same(lastQuick, addr) && held.value && addr[0] === 'backpack') {
      run('consolidate')
      lastQuick = undefined
      return
    }
    const stack = groups.value[addr[0]][addr[1]]
    lastQuick =
      stack && stack.item === held.value?.item && stack.durability === held.value?.durability
        ? addr
        : undefined
    activate(addr, false, true)
    return
  }
  if (e.detail === 2 && e.button === 0 && held.value) {
    run('gather')
    return
  }
  if (!held.value) {
    activate(addr, e.button === 2)
    return
  }
  drag.value = { start: addr, right: e.button === 2, fill: false, slots: [] }
  include(addr)
}
function release(e: MouseEvent) {
  const d = drag.value
  if (!d) return
  drag.value = undefined
  if (d.slots.length > 1 || (d.slots.length === 1 && !same(d.slots[0], d.start))) {
    run({ spread: { slots: d.slots, right: d.right, fill: d.fill } })
  } else if (!d.fill) activate(d.start, d.right)
  if (e.target instanceof HTMLElement && e.target.closest('[data-slot]')) e.preventDefault()
}
function key(e: KeyboardEvent) {
  if (!root.value) return
  if (!(e.target instanceof HTMLInputElement)) {
    const cell =
      root.value?.querySelector<HTMLElement>('[data-slot]:hover,[data-choice]:hover') ??
      (e.target as HTMLElement)
    const addr = cell.dataset.slot ? (JSON.parse(cell.dataset.slot) as Address) : undefined
    if (/^Digit[1-9]$/.test(e.code)) {
      const index = Number(e.code.slice(-1)) - 1
      if (addr) run({ hotbar: { from: addr, index } })
      else if (cell.dataset.choice !== undefined) emit('choose', Number(cell.dataset.choice), index)
      else if (props.creative) emit('select', index)
      e.preventDefault()
      return
    }
    if (survival && addr && e.code === 'KeyF') {
      if (!e.repeat) run({ offhand: addr })
      e.preventDefault()
      return
    }
    if (e.code === 'KeyQ' && (addr || held.value)) {
      e.stopPropagation()
      run({ throw: { from: held.value ? null : addr, one: !e.ctrlKey } })
      e.preventDefault()
      return
    }
  }
  if (e.code.startsWith('Arrow') && !(e.target instanceof HTMLInputElement && e.isTrusted)) {
    e.stopPropagation()
    e.preventDefault()
    if (e.target === document.body || e.target === root.value)
      root.value.querySelector<HTMLElement>('[data-slot]')?.focus()
    else moveInventoryFocus(root.value, e.target as HTMLElement, e.code)
    return
  }
  if (e.target instanceof HTMLInputElement) return
  const slot = (e.target as HTMLElement).dataset.slot
  if (!slot) return
  const address = JSON.parse(slot) as Address
  if (e.code === 'Space') activate(address, true)
  else if (e.code === 'Enter' && e.shiftKey) activate(address, false, true)
  else return
  e.preventDefault()
}
onMounted(() => {
  if (props.startCrafting && sheet) toggleBook()
  else if (sheet && !props.usingPad) root.value?.focus()
  else
    nextTick(() => {
      if (!root.value) return
      const preferred = props.startCrafting ? '.grid [data-slot]' : '.backpack [data-slot]'
      const first =
        root.value.querySelector<HTMLElement>(preferred) ??
        root.value.querySelector<HTMLElement>('[data-slot]')
      first?.focus()
    })
  window.addEventListener(
    'mousemove',
    (e) => {
      pointer.value = { x: e.clientX + 10, y: e.clientY + 10 }
    },
    { signal },
  )
  // A click outside the inventory drops the stack and clears button focus.
  // The next hovered slot still accepts keyboard actions.
  window.addEventListener(
    'keydown',
    (e) => {
      if (e.target === document.body && !e.defaultPrevented && !e.repeat) key(e)
    },
    { signal },
  )
  window.addEventListener('mouseup', release, { signal })
  window.addEventListener(
    'blur',
    () => {
      drag.value = undefined
    },
    { signal },
  )
  window.addEventListener(
    'mousedown',
    (e) => {
      if (
        root.value &&
        held.value &&
        e.button !== 1 &&
        !e.composedPath().includes(root.value!.parentElement!)
      )
        run({ throw: { from: null, one: e.button === 2 } })
    },
    { signal, capture: true },
  )
  window.addEventListener('contextmenu', (e) => e.preventDefault(), { signal })
})
</script>
<template>
  <Teleport
    to="body"
    v-if="usingPad && settings.guide && (sheet || (creative && ui.tabs.length && !personal))"
  >
    <KeyGuide
      class="bag-hints"
      :settings="settings"
      pad
      menu
      :inventory="sheet"
      :catalog="!sheet"
    />
  </Teleport>
  <CreativeCatalog
    v-if="creative && ui.tabs.length && !personal"
    :ui="ui"
    :palette="palette"
    :icons="icons"
    :colors="colors"
    :hotbar="hotbar"
    :active="active"
    :using-pad="usingPad"
    @choose="(id, slot) => emit('choose', id, slot)"
    @bag="openBag"
    @select="emit('select', $event)"
  />
  <div
    v-else
    class="inventory"
    ref="root"
    :class="{
      'pad-input': usingPad,
      compact: !sheet && !ui.portable,
      creative: creative && !ui.tabs.length,
      'survival-sheet': sheet,
    }"
    tabindex="-1"
    @keydown="key"
    @dragstart.prevent
  >
    <Teleport to="body">
      <div
        v-if="held && pointer && !usingPad"
        aria-hidden="true"
        class="carried"
        :style="{ left: pointer.x + 'px', top: pointer.y + 'px' }"
      >
        <i v-if="icons[held.item]" :style="itemStyle(held)"></i>
        <abbr v-else>{{ name(held.item).slice(0, 2) }}</abbr>
        <b v-if="!sheet || preview.left > 1">{{ preview.left }}</b>
      </div>
    </Teleport>
    <div v-if="!sheet" class="top">
      <strong>{{ t('bag.title') }}</strong>
      <button v-if="personal" class="quiet to-catalog" @click="settle() && (personal = false)">
        {{ t('play.inventory') }}
      </button>
      <button class="quiet" @click="emit('close')">{{ t('play.back') }}</button>
    </div>
    <KeyGuide
      v-if="!sheet && usingPad && settings.guide"
      class="guide"
      :settings="settings"
      pad
      menu
      inventory
    />
    <small v-if="!sheet && !usingPad" class="guide">{{ t('bag.keys') }}</small>

    <InventoryPlayer v-if="sheet" />
    <button
      v-if="sheet"
      class="recipe-toggle"
      :title="t('bag.recipeBook')"
      :aria-label="t('bag.recipeBook')"
      :aria-expanded="bookOpen"
      @click="toggleBook"
    ></button>
    <RecipeBook
      v-if="bookOpen"
      :recipes="recipes"
      :icons="icons"
      :name="name"
      :ghost="ghost"
      @choose="pickRecipe"
    />
    <div class="layout">
      <UiPanel v-for="panel in panels" :key="panel.id" :panel="panel">
        <template #action="{ action, label }">
          <template v-if="sheet && action === 'craft'">
            <span class="item-name">{{ label }}</span>
            <template v-if="view.output">
              <i aria-hidden="true" :title="label" :style="itemStyle(view.output)"></i>
              <b v-if="view.output.count > 1" aria-hidden="true">{{ view.output.count }}</b>
            </template>
          </template>
          <template v-else>{{ label }}</template>
        </template>
        <template #default="{ group, columns }">
          <div class="cells" :style="{ '--columns': columns }">
            <button
              v-for="(stack, i) in displayed(group)"
              :key="i"
              class="quiet cell"
              :class="{
                hand: group === 'backpack' && !creative && i < 9 && columns === 9,
                marked: drag?.slots.some((a) => same(a, [group, i])),
              }"
              :data-slot="JSON.stringify([group, i])"
              :aria-pressed="same(source, [group, i])"
              :aria-label="
                t('bag.slot', {
                  group: group === 'kiln' ? ui.slotLabel(i) : t(`bag.${group}`),
                  index: i + 1,
                  item: description(stack),
                })
              "
              :title="description(stack)"
              @mousedown="down($event, [group, i])"
              @mouseenter="include([group, i])"
              @click="!$event.detail && activate([group, i], false, $event.shiftKey)"
              @contextmenu.prevent="!$event.isTrusted && activate([group, i], true)"
            >
              <span v-if="group === 'kiln' && !stack">{{ ui.slotLabel(i) }}</span>
              <template v-if="stack">
                <i v-if="icons[stack.item]" :style="itemStyle(stack)"></i>
                <abbr
                  v-else
                  :style="{ background: colors[palette.indexOf(stack.item)] ?? '#5e5260' }"
                  >{{ name(stack.item).slice(0, 2) }}</abbr
                >
                <span class="item-name">{{ name(stack.item) }}</span>
                <b
                  v-if="!sheet || stack.count > 1"
                  :class="{ capped: preview.capped.has(group + i) }"
                  >{{ stack.count }}</b
                >
                <em v-if="stack.durability !== undefined">{{ stack.durability }}</em>
              </template>
            </button>
          </div>
        </template>
      </UiPanel>
      <section class="tools">
        <template v-if="survival">
          <div v-for="group in equipment" :key="group" :class="group">
            <button
              v-for="(stack, i) in displayed(group)"
              :key="i"
              class="quiet cell"
              :class="{ marked: drag?.slots.some((a) => same(a, [group, i])) }"
              :data-slot="JSON.stringify([group, i])"
              :aria-pressed="same(source, [group, i])"
              :aria-label="
                t('bag.slot', {
                  group: t(group === 'offhand' ? 'bag.offhand' : `bag.${armorNames[i]!}`),
                  index: i + 1,
                  item: description(stack),
                })
              "
              :title="
                stack
                  ? description(stack)
                  : t(group === 'offhand' ? 'bag.offhand' : `bag.${armorNames[i]!}`)
              "
              @mousedown="down($event, [group, i])"
              @mouseenter="include([group, i])"
              @click="!$event.detail && activate([group, i], false, $event.shiftKey)"
              @contextmenu.prevent="!$event.isTrusted && activate([group, i], true)"
            >
              <i v-if="stack" :style="itemStyle(stack)"></i>
              <i
                v-else-if="sheet"
                :style="{
                  backgroundImage:
                    'var(--pack-armor_' + (group === 'offhand' ? 'offhand' : armorSprites[i]) + ')',
                }"
              ></i>
              <span v-else>{{
                t(group === 'offhand' ? 'bag.offhand' : `bag.${armorNames[i]!}`)
              }}</span>
              <b v-if="stack && stack.count > 1">{{ stack.count }}</b>
            </button>
          </div>
        </template>
        <div class="context-actions">
          <div aria-live="polite" class="notice">
            <template v-if="blocked">{{ t('bag.blocked') }}</template>
            <template v-else-if="held && (!sheet || usingPad)">{{ description(held) }}</template>
          </div>
          <button v-if="life && view.canEat" class="quiet eat" @click="run('eatheld')">
            {{ t('survival.eat') }}
          </button>
          <button
            v-if="!survival && life && view.canEquip"
            class="quiet equip"
            @click="run('equipheld')"
          >
            {{ t('survival.equip') }}
          </button>
          <button v-if="!survival && firstEquipped" class="quiet unequip" @click="run('unequip')">
            {{ t('survival.unequip', { name: name(firstEquipped.item) }) }}
          </button>
          <button
            v-for="(a, id) in life?.effects"
            :key="id"
            class="quiet dispel"
            @click="run({ dispel: id })"
          >
            {{
              t('survival.dispel', {
                name: ui.effect(id),
                layers: a.layers,
                time: Math.ceil(a.remaining / 60),
              })
            }}
          </button>
          <button
            v-if="held && (!sheet || usingPad)"
            class="quiet"
            @click="run({ throw: { from: null, one: false } })"
          >
            {{ t('bag.drop') }}
          </button>
          <small v-for="(hint, index) in ui.extraHints()" :key="index">{{ hint }}</small>
          <h3 v-if="view.nearby.length">{{ t('bag.ground') }}</h3>

          <button v-for="i in view.nearby" :key="i" class="quiet" @click="run({ pickup: i })">
            {{ t('bag.pickup', { item: description(view.items.workshop.ground[i]!.stack) }) }}
          </button>
        </div>
      </section>
      <section v-if="creative && !ui.tabs.length" class="catalog">
        <h3>{{ t('play.inventory') }}</h3>
        <input v-model="query" :aria-label="t('play.search')" :placeholder="t('play.search')" />
        <div class="choices">
          <button
            v-for="{ id, label } in choices"
            :key="id"
            :data-choice="id"
            :title="label"
            class="quiet cell"
            @mousedown.middle.prevent="run({ palette: palette[id] })"
            @click="$event.shiftKey ? run({ palette: palette[id] }) : emit('choose', id)"
          >
            <i :style="{ color: colors[id], backgroundImage: icons[palette[id]!] }"></i
            ><span class="item-name">{{ label }}</span>
          </button>
        </div>
        <small v-if="!choices.length">{{ t('play.empty') }}</small>
      </section>
    </div>
    <div
      v-if="creative && !ui.tabs.length"
      class="quickbar"
      role="group"
      :aria-label="t('play.bar')"
    >
      <button
        v-for="(id, i) in hotbar"
        :key="i"
        type="button"
        class="cell quiet"
        :title="name(palette[id]!)"
        :aria-label="name(palette[id]!)"
        :aria-pressed="active === i"
        @click="emit('select', i)"
      >
        <i :style="{ color: colors[id], backgroundImage: icons[palette[id]!] }"></i
        ><b>{{ i + 1 }}</b>
      </button>
    </div>
  </div>
</template>
<style scoped>
.top {
  position: relative;
  background: var(--cv-surface, #102336);
  z-index: 1;
  padding: 6px 0;
  margin: -6px 0 0;
  display: flex;
  justify-content: space-between;

  align-items: center;
  font-size: 22px;
}
.layout {
  display: grid;
  grid-template-columns: 5fr 2fr 3fr;
  gap: 8px 14px;
  align-items: start;
}
section {
  min-width: 0;
}
.chest {
  grid-row: 2;
}
.tools {
  grid-row: 2;
  grid-column: 2;
}
.catalog {
  grid-row: 1/3;
  grid-column: 3;
}
h3 {
  color: var(--cv-accent, #ffda87);
  font-size: 15px;
  margin: 10px 0 6px;
}
small {
  display: block;
  color: #c3d7e2;
  line-height: 1.6;
}
.cells,
.choices {
  display: grid;
  gap: 2px;
}
.choices {
  grid-template-columns: repeat(5, minmax(0, 1fr));
  max-height: 314px;
  overflow: auto;
}
.inventory button {
  margin: 0;
  padding: 8px;
  font-size: 14px;
}
.inventory .cell {
  position: relative;
  height: 45px;
  border-radius: var(--cv-radius, 0);
  padding: 2px;
  font-size: 11px;
}
.inventory .cell:not(:hover, :focus-visible, [aria-pressed='true']) {
  background: var(--cv-slot, #23374d);
}
.cell span {
  display: block;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.cell b,
.cell em {
  position: absolute;
  bottom: 2px;
  right: 4px;
  font: bold 15px monospace;
  text-shadow: 0 1px 3px black;
}
.cell em {
  top: 2px;
  bottom: auto;
  right: auto;
  left: 5px;
  color: #75e4cf;
  font-style: normal;
}
i {
  display: block;
  width: min(80%, 32px);
  aspect-ratio: 8/9;
  margin: 3px auto;
  background:
    linear-gradient(30deg, #0003 33%, transparent 33%),
    linear-gradient(150deg, #fff4 33%, transparent 33%), currentColor;
  background-size: 100% 100%;
  image-rendering: pixelated;
  clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
}
.choices i {
  display: inline-block;
  width: min(30px, 90%);
  height: auto;
  vertical-align: middle;
  margin: 0;
}
.inventory .choices button {
  padding: 2px;
  height: 38px;
  font-size: 13px;
}
input {
  box-sizing: border-box;
  width: 100%;
  margin-bottom: 6px;
  background: #09172b;
  border: 1px solid #647d90;
  color: white;
  padding: 8px;
}
.notice {
  margin: 10px 0;
  color: var(--cv-accent, #ffda87);
}
.tools button {
  margin: 0 8px 6px 0;
}
.kiln,
.extension {
  grid-column: 1/-1;
}
.kiln .cells {
  grid-row: 1/3;
  grid-column: 2;
}
.kiln {
  grid-row: 3;
}
@media (max-width: 860px) {
  .layout {
    grid-template-columns: 3fr 1fr;
  }
  .tools {
    grid-column: 2;
  }
  .kiln {
    grid-row: 4;
  }
  .catalog {
    grid-column: 1/-1;
    grid-row: 3;
  }
  .choices {
    grid-template-columns: repeat(5, 1fr);
  }
}
.cells {
  grid-template-columns: repeat(var(--columns), minmax(0, 1fr));
}

.cells .hand {
  order: 1;
  margin-top: 8px;
}
.quickbar {
  display: grid;
  grid-template-columns: repeat(9, minmax(0, 1fr));
  width: min(100%, 480px);
  margin: 16px auto 0;
}
.inventory .item-name {
  position: absolute;
  clip-path: inset(100%);
  width: 1px;
  height: 1px;
}
.inventory .cell {
  border: 0;
  box-shadow:
    inset 3px 3px #34323c99,
    inset -3px -3px #ffffffbb;
}
.inventory .cell[aria-pressed='true'] {
  background: #514963;
  box-shadow: inset 0 0 0 3px var(--cv-accent, #fff3a1);
}
.inventory.pad-input :deep(:focus),
.inventory .cell:focus-visible {
  outline: 3px solid #ffe58a;
  outline-offset: -3px;
}
.session:not([data-theme]) .inventory {
  color: #34323c;
  --cv-accent: #34323c;
  --cv-slot: #85858b;
  --cv-surface: #c7c7c7;
}
.session:not([data-theme]) .inventory :deep(small) {
  color: #363642;
}
.session:not([data-theme]) .inventory :deep(.extension) {
  background: #a7a7ac;
}
.inventory :deep(.ui-panel button:not(.quiet)) {
  background-color: #6f7075;
}
.inventory .choices button {
  display: flex;
  align-items: center;
  justify-content: center;
  flex-wrap: wrap;
}
.layout {
  align-content: start;
}
@media (max-width: 650px) {
  .layout {
    display: flex;
    flex-direction: column;
    align-items: stretch;
  }
  .inventory .cell {
    height: 40px;
  }
  .choices {
    grid-template-columns: repeat(3, minmax(0, 1fr));
  }
}
.layout:not(:has(.catalog)) .tools {
  grid-column: 2/-1;
}
.layout:not(:has(.catalog)) .grid {
  grid-column: 2/-1;
}
.layout:not(:has(.catalog)) .grid .cells {
  max-width: 112px;
}
.layout:not(:has(.catalog)) {
  grid-template-columns: 6fr 3fr;
}
.inventory abbr {
  display: inline-block;
  padding: 3px;
  max-width: 92%;
  overflow: hidden;
  white-space: nowrap;
  box-shadow:
    inset -2px -3px #0005,
    inset 2px 2px #fff5;
}
.inventory .cell:not(:disabled):hover {
  background: #c6cad6;
}

.inventory {
  position: relative;
  user-select: none;
}
.bag-hints {
  position: fixed;
  bottom: 8px;
  right: 8px;
  z-index: 1;
}
.inventory .key-guide.guide {
  justify-content: flex-start;
  gap: 4px;
  font-size: 12px;
}
.inventory .guide {
  margin: 4px 0;
}
.cell b.capped {
  color: #ffed59;
}
.inventory .marked {
  background: #d5d5e0 !important;
}
.carried {
  position: fixed;
  z-index: 1000;
  width: 39px;
  height: 40px;
  color: white;
  text-shadow: 2px 2px #111;
  pointer-events: none;
}
.carried b {
  position: absolute;
  right: 0;
  bottom: 0;
  font: bold 18px monospace;
}
.carried abbr {
  display: inline-block;
  padding: 5px;
  background: #45414e;
}
.notice:empty {
  display: none;
}
.compact .layout {
  grid-template-columns: minmax(0, 1fr) minmax(218px, 1fr);
  grid-template-rows: auto auto;
  gap: 4px 10px;
}
.compact .layout .tools {
  grid-area: 1 / 1;
  align-self: center;
}
.compact .layout .grid {
  grid-area: 1 / 2;
  display: grid;
  grid-template-columns: 94px minmax(0, 1fr);
  gap: 4px 10px;
}
.compact .grid :deep(h3),
.compact .grid :deep(small) {
  grid-column: 1/-1;
}
.compact .grid .cells {
  grid-row: 2/4;
}
.compact .grid :deep(button.craft),
.compact .grid :deep(button.recipes) {
  margin: 0;
}
.compact .layout .backpack {
  grid-area: 2 / 1 / 3 / 3;
}
.compact.creative .layout {
  grid-template-columns: 1fr 226px 1.65fr;
  column-gap: 18px;
}
.compact .choices {
  grid-template-columns: repeat(7, minmax(0, 1fr));
  max-height: 284px;
}
.compact .cell {
  height: 44px;
}
.compact .quickbar {
  margin-top: 12px;
}
.compact .tools {
  max-height: 128px;
  overflow: auto;
}
.compact :is(.armor, .offhand) {
  display: inline-flex;
  vertical-align: top;
}
.compact :is(.armor, .offhand) .cell {
  width: 48px;
}
.inventory .cell > * {
  pointer-events: none;
}
.inventory .cell b {
  color: #fff;
  text-shadow: 2px 2px #14131a;
}
.inventory .cell[aria-pressed='true'] {
  background: #77767f;
}
@media (max-width: 860px) {
  .compact.creative .layout {
    grid-template-columns: 1fr 1fr;
  }
  .compact .layout .catalog {
    grid-column: 1/-1;
    grid-row: 3;
  }
}
@media (max-width: 500px) {
  .compact .layout {
    display: flex;
    flex-direction: column;
  }
  .compact .layout .tools {
    align-self: stretch;
  }
}
</style>
<style scoped>
/* Pixel coordinates in the inventory sheet, before the session's GUI zoom. */
.survival-sheet {
  width: 176px;
  height: 166px;
  outline: none;
  background: var(--pack-survival_sheet) left top/256px 256px no-repeat;
  image-rendering: pixelated;
}
.inventory.survival-sheet button.recipe-toggle {
  position: absolute;
  left: 104px;
  top: 61px;
  width: 20px;
  height: 18px;
  min-width: 0;
  min-height: 0;
  margin: 0;
  padding: 0;
  border: 0 !important;
  border-image: none !important;
  box-shadow: none;
  background: var(--pack-recipe_button) center/contain no-repeat !important;
}
.inventory.survival-sheet button.recipe-toggle:is(:hover, :focus-visible) {
  background-image: var(--pack-recipe_button_highlighted) !important;
}
.survival-sheet .layout,
.survival-sheet .tools {
  display: contents;
}
.survival-sheet .backpack :deep(h3) {
  display: none;
}
.survival-sheet .grid :deep(h3) {
  position: absolute;
  left: 97px;
  top: 6px;
  margin: 0;
  font: normal 8px/9px sans-serif;
  color: #404040;
}
.survival-sheet .cells,
.survival-sheet .armor,
.survival-sheet .offhand {
  position: absolute;
  display: grid;
  gap: 0;
  grid-template-columns: repeat(var(--columns, 1), 18px);
}
.survival-sheet .backpack .cells {
  left: 7px;
  top: 83px;
}
.survival-sheet .grid .cells {
  left: 97px;
  top: 17px;
}
.survival-sheet .armor {
  left: 7px;
  top: 7px;
}
.survival-sheet .offhand {
  left: 76px;
  top: 61px;
}
.survival-sheet .grid :deep(button.craft) {
  position: absolute;
  left: 153px;
  top: 27px;
}
.inventory.survival-sheet .cell,
.inventory.survival-sheet :deep(button.craft) {
  display: grid;
  place-items: center;
  box-sizing: border-box;
  height: 18px;
  width: 18px;
  min-width: 0;
  min-height: 0;
  padding: 0;
  margin: 0;
  border: 0 !important;
  border-image: none !important;
  border-radius: 0;
  box-shadow: none;
  background: transparent !important;
  opacity: 1;
}
.survival-sheet .backpack .cell.hand {
  margin-top: 4px;
}
.survival-sheet :is(.cell, .marked):is(:hover, :focus-visible, .marked)::after,
.survival-sheet .grid :deep(.craft:enabled:hover::after) {
  content: '';
  position: absolute;
  inset: 1px;
  background: #ffffff75;
  pointer-events: none;
}
.survival-sheet.pad-input :deep(:focus),
.survival-sheet .cell:focus-visible {
  outline: 1px solid white;
  outline-offset: -1px;
}
.survival-sheet i {
  width: 16px;
  height: 16px;
  margin: 0;
  background: transparent center/contain no-repeat;
  clip-path: none;
}
.survival-sheet .cell b,
.survival-sheet .grid b,
.survival-sheet .cell em {
  position: absolute;
  bottom: 0;
  right: 1px;
  font: bold 8px/9px monospace;
  color: white;
  text-shadow: 1px 1px #353535;
}
.survival-sheet .cell em {
  top: 0;
  left: 1px;
  bottom: auto;
  color: #75e4cf;
}
.survival-sheet .context-actions {
  position: absolute;
  top: 100%;
  left: 0;
  width: 100%;
  max-height: max(20px, calc(50dvh / 3 - 83px));
  overflow: auto;
  font-size: 8px;
}
.survival-sheet .context-actions :is(button, small, h3, .notice) {
  font-size: 8px;
  color: white;
  margin: 1px;
  padding: 3px;
  text-shadow: 1px 1px black;
}
</style>
