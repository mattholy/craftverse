<script lang="ts">
import type { Recipe, Stack, UiHost } from './ui/host'
import type { TableOperation } from './tableInput'

export type { TableOperation }

export interface BlockPanelView {
  kind: 'crafting' | 'storage' | 'processing'
  block: string
  slots: (Stack | null)[]
  output: Stack | null
  backpack: (Stack | null)[]
  progress: number
  fuel?: number | null
  cursor?: Stack | null
  cursorLimit?: number
  revision?: number | null
}
</script>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import RecipeBook, { recipeTexture, useRecipeGhost } from './RecipeBook.vue'
import { panelTexture } from './defaultTiles'
import { t } from './i18n'
import { canTransfer, useTableInput, type Address } from './tableInput'

// The host issues revisions for writable containers and a book for crafting.
const props = defineProps<{
  view: BlockPanelView
  ui: Pick<UiHost, 'name'>
  icons: Record<string, string>
  colors?: readonly string[]
  palette?: readonly string[]
  recipes?: Recipe[]
  chosen?: Recipe
  rejected?: boolean
}>()
const emit = defineEmits<{
  close: []
  choose: [recipe: Recipe]
  operate: [action: TableOperation]
}>()
const closeButton = ref<HTMLButtonElement>()
const bookButton = ref<HTMLButtonElement>()
const panel = ref<HTMLElement>()
const craftButton = () => panel.value?.querySelector<HTMLButtonElement>('.output .craft')
const bookOpen = ref(false)
const texturedButton = recipeTexture('button')
const recipes = computed(() => (props.view.kind === 'crafting' ? props.recipes : undefined))
const editable = computed(() => !!recipes.value || canTransfer(props.view))
const { pointer, preview, down, include, activate, key, focus, point } = useTableInput(
  panel,
  () => (editable.value ? props.view : undefined),
  (action) => emit('operate', action),
)
const cursor = computed(() => editable.value && props.view.cursor)
const missing = computed(() => recipes.value && props.chosen?.available === false)
const ghost = useRecipeGhost(() =>
  missing.value &&
  !props.view.output &&
  !props.view.slots.some(Boolean) &&
  !preview.value.cells.size
    ? props.chosen
    : undefined,
)
const craftLabel = computed(() => {
  if (props.view.output) return t('bag.craft', { item: description(props.view.output) })
  if (ghost.value) return t('bag.unavailable', { item: description(ghost.value.output) })
  return t('blockPanel.output')
})
function craft(event: MouseEvent) {
  if (!recipes.value || !props.view.output) return
  if (!event.detail) focus(event.currentTarget as HTMLElement)
  else point(event)
  emit('operate', event.shiftKey ? 'craft_all' : 'craft')
}
function choose(recipe: Recipe) {
  emit('choose', recipe)
  if (recipe.available) nextTick(() => craftButton()?.focus())
}
watch(
  () => !!props.view.output,
  (ready) => {
    if (ready || document.activeElement !== craftButton()) return
    nextTick(() => {
      const selected = panel.value?.querySelector<HTMLButtonElement>(
        '.results button[aria-current="true"]',
      )
      const target = selected ?? bookButton.value
      target?.focus()
    })
  },
)
// The parent overlay becomes visible in the same render pass.
onMounted(() =>
  nextTick(() => {
    const slot = panel.value?.querySelector<HTMLButtonElement>('.workspace button')
    ;(bookButton.value ?? slot ?? closeButton.value)?.focus()
  }),
)
const sixRows = computed(
  () =>
    props.view.kind === 'storage' &&
    props.view.slots.length === 54 &&
    props.view.backpack.length === 36,
)
const sheet = computed(() => {
  const { kind, slots, backpack } = props.view
  const size = { crafting: 9, storage: sixRows.value ? 54 : 27, processing: 2 }
  return slots.length === size[kind] && backpack.length === 36 && panelTexture(kind)
})
const heading = computed(() => t(`blockPanel.${props.view.kind}`))
const groups = computed(() => {
  const { kind, backpack } = props.view
  const { slots, output } = ghost.value ?? props.view
  function group(id: string, title: string, stacks: (Stack | null)[], source?: Address[0]) {
    return {
      id,
      title,
      cells: stacks.map((stack, i) => {
        const address: Address | undefined =
          editable.value && source ? [source, id === 'bag' ? 9 + i : i] : undefined
        const projected = address && preview.value.cells.get(address.join())
        const label =
          source === 'grid' && kind === 'processing' && props.view.fuel != null
            ? t(i === 0 ? 'bag.input' : 'blockPanel.fuel')
            : title
        return { address, label, stack: projected ?? stack, marked: !!projected }
      }),
    }
  }
  const result = [group('workspace', heading.value, slots, 'grid')]
  if (kind !== 'storage')
    result.push(
      group(
        'output',
        t('blockPanel.output'),
        [output],
        kind === 'processing' ? 'output' : undefined,
      ),
    )
  if (backpack.length > 9)
    result.push(group('bag', t('bag.backpack'), backpack.slice(9), 'backpack'))
  result.push(group('bar', t('play.bar'), backpack.slice(0, 9), 'backpack'))
  return result
})
function description(stack: Stack | null) {
  if (!stack) return t('bag.empty')
  const params = { name: props.ui.name(stack.item), count: stack.count }
  return stack.durability === undefined
    ? t('bag.stack', params)
    : t('bag.tool', { ...params, value: stack.durability })
}
function tab(event: KeyboardEvent) {
  const targets = panel.value!.querySelectorAll<HTMLElement>(
    ':is(button:enabled, input:enabled, [tabindex="0"])',
  )
  const next =
    Array.from(targets).indexOf(document.activeElement as HTMLElement) + (event.shiftKey ? -1 : 1)
  const target = targets[(next + targets.length) % targets.length]
  target?.focus()
  if (target && cursor.value) focus(target)
}
</script>

<template>
  <section
    ref="panel"
    class="block-panel survival-sheet"
    :class="{ sheet, inventory: editable, 'six-rows': sixRows }"
    :data-block-panel="view.kind"
    :data-block="view.block"
    role="dialog"
    aria-modal="true"
    :aria-label="heading"
    :aria-describedby="editable ? undefined : 'panel-readonly'"
    @keydown.tab.prevent="tab"
    @keydown="key"
    @dragstart.prevent
  >
    <header>
      <strong>{{ heading }}</strong>
      <span v-if="!editable" id="panel-readonly">{{ t('blockPanel.readOnly') }}</span>
      <span v-else-if="rejected || missing" class="notice" role="status">{{
        t(rejected ? 'blockPanel.rejected' : 'blockPanel.unavailable')
      }}</span>
      <button
        ref="closeButton"
        type="button"
        :aria-label="t('blockPanel.close')"
        :title="t('blockPanel.close')"
        @click="emit('close')"
      >
        <svg viewBox="0 0 10 10" aria-hidden="true">
          <path d="M2 2 8 8 M2 8 8 2" stroke="currentColor" stroke-width="1.5" />
        </svg>
      </button>
    </header>
    <template v-if="recipes">
      <button
        ref="bookButton"
        type="button"
        class="recipe-toggle"
        :class="{ sprite: texturedButton }"
        :title="t('bag.recipeBook')"
        :aria-label="t('bag.recipeBook')"
        :aria-expanded="bookOpen"
        @click="bookOpen = !bookOpen"
      >
        {{ texturedButton ? '' : t('bag.recipeBook') }}
      </button>
      <RecipeBook
        v-if="bookOpen"
        :recipes="recipes"
        :icons="icons"
        :name="ui.name"
        :selected="chosen?.id"
        @choose="choose"
      />
    </template>
    <span class="bag-title">{{ t('bag.backpack') }}</span>
    <div
      v-for="group in groups"
      :key="group.id"
      role="group"
      :aria-label="group.title"
      :class="['slots', group.id, { scroll: !sixRows && group.cells.length > 27 }]"
      :data-panel-group="group.id"
      :data-size="group.cells.length"
      :tabindex="!sixRows && group.cells.length > 27 ? 0 : undefined"
    >
      <component
        :is="address ? 'button' : 'span'"
        v-for="({ stack, address, label, marked }, i) in group.cells"
        :type="address ? 'button' : undefined"
        :data-slot="address && JSON.stringify(address)"
        :key="i"
        class="slot"
        :class="{
          cell: address,
          marked,
          ghost: ghost && stack && (group.id === 'workspace' || group.id === 'output'),
        }"
        :role="address ? undefined : 'img'"
        :aria-hidden="(recipes && group.id === 'output') || undefined"
        :aria-label="t('bag.slot', { group: label, index: i + 1, item: description(stack) })"
        :title="description(stack)"
        @mousedown="address && down($event, address)"
        @mouseenter="address && include(address)"
        @click="
          address &&
          !$event.detail &&
          activate(address, false, $event.shiftKey, $event.currentTarget)
        "
        @contextmenu.prevent="
          address && !$event.isTrusted && activate(address, true, false, $event.currentTarget)
        "
      >
        <template v-if="stack">
          <i v-if="icons[stack.item]" :style="{ backgroundImage: icons[stack.item] }"></i>
          <abbr v-else :style="{ backgroundColor: colors?.[palette?.indexOf(stack.item) ?? -1] }">
            <span>{{ ui.name(stack.item) }}</span>
          </abbr>
          <b v-if="stack.count > 1">{{ stack.count }}</b>
          <em v-if="stack.durability !== undefined">{{ stack.durability }}</em>
        </template>
      </component>
      <button
        v-if="recipes && group.id === 'output'"
        class="craft"
        type="button"
        data-slot="output"
        :disabled="!view.output"
        :aria-label="craftLabel"
        :title="craftLabel"
        @click="craft"
        @contextmenu.prevent="craft"
      ></button>
    </div>
    <div
      v-if="cursor"
      class="table-cursor"
      :style="pointer && { left: pointer.x + 'px', top: pointer.y + 'px' }"
      role="img"
      aria-live="polite"
      :aria-label="t('bag.moving', { item: description(cursor) })"
      :title="description(cursor)"
    >
      <i v-if="icons[cursor.item]" :style="{ backgroundImage: icons[cursor.item] }"></i>
      <abbr v-else>{{ ui.name(cursor.item) }}</abbr>
      <b v-if="preview.left !== 1">{{ preview.left }}</b>
    </div>
    <span v-if="view.kind === 'crafting'" class="arrow" aria-hidden="true"></span>
    <template v-if="view.kind === 'processing'">
      <span
        v-if="view.fuel != null"
        class="heat"
        role="meter"
        :aria-label="t('blockPanel.fuel')"
        aria-valuemin="0"
        aria-valuemax="100"
        :aria-valuenow="view.fuel"
        :style="{ '--fuel': view.fuel + '%' }"
      >
        <i :class="{ sprite: panelTexture('flame') }"></i>
      </span>
      <span
        class="arrow"
        role="progressbar"
        :aria-label="t('bag.firing', { percent: view.progress })"
        :aria-valuenow="view.progress"
        :style="{ '--done': view.progress + '%' }"
      >
        <i :class="{ sprite: panelTexture('progress') }"></i>
      </span>
    </template>
  </section>
</template>

<style scoped>
/* Coordinates in the unscaled 176 × 166 panel. WorldSession provides GUI zoom. */
.block-panel {
  position: relative;
  width: 176px;
  height: 166px;
  background: #c6c6c6;
  color: #383838;
  box-shadow:
    inset 0 0 0 1px #111,
    inset 3px 3px white,
    inset -3px -3px #555;
  font: 8px/10px sans-serif;
  image-rendering: pixelated;
  user-select: none;
}
.sheet {
  background: var(--sheet) left top/256px 256px no-repeat;
  box-shadow: none;
}
[data-block-panel='crafting'] {
  --sheet: var(--pack-panel_crafting);
}
[data-block-panel='processing'] {
  --sheet: var(--pack-panel_processing);
}
/* The native storage sheet holds six rows. Short panels skip the middle three. */
.six-rows {
  --extra-rows: 54px;
  height: 220px;
}
.sheet[data-block-panel='storage'] {
  isolation: isolate;
  background: none;
}
.sheet[data-block-panel='storage']::before,
.sheet[data-block-panel='storage']::after {
  position: absolute;
  content: '';
  inset: 0 0 95px;
  background: var(--pack-panel_storage) left top/256px 256px no-repeat;
  pointer-events: none;
  z-index: -1;
}
.sheet[data-block-panel='storage']::after {
  inset: calc(71px + var(--extra-rows, 0px)) 0 0;
  background-position-y: -127px;
}
header {
  position: absolute;
  inset: 3px 5px auto 7px;
  display: flex;
  align-items: center;
  gap: 5px;
}
strong {
  flex: 1;
  font-weight: normal;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.block-panel header button {
  width: 13px;
  height: 12px;
  padding: 0;
  background: #787878 !important;
  border: 1px solid #404040;
  border-image: none !important;
  box-shadow:
    inset 1px 1px #ddd,
    inset -1px -1px #555 !important;
}
button svg {
  display: block;
  margin: auto;
  width: 9px;
}
.block-panel button:is(:enabled:hover, :focus-visible),
.block-panel.inventory button:focus,
.scroll:focus-visible {
  outline: 1px solid #fff;
  outline-offset: 0;
}
.notice {
  color: #7e211a;
}
.block-panel .recipe-toggle {
  position: absolute;
  left: 5px;
  top: 34px;
  width: 20px;
  height: 18px;
  padding: 0;
  font: bold 6px/7px sans-serif;
  text-shadow: 1px 1px #222;
  border: 0;
  border-image: none !important;
  background: #666 !important;
  box-shadow:
    inset 1px 1px #ddd,
    inset -1px -1px #333;
}
.block-panel .recipe-toggle.sprite {
  background: var(--pack-recipe_button) center/contain no-repeat !important;
  box-shadow: none;
}
.block-panel .recipe-toggle.sprite:is(:hover, :focus-visible) {
  background-image: var(--pack-recipe_button_highlighted, var(--pack-recipe_button)) !important;
}
.bag-title {
  position: absolute;
  top: calc(72px + var(--extra-rows, 0px));
  left: 7px;
}
.slots {
  position: absolute;
  display: grid;
  left: 7px;
  grid-template-columns: repeat(9, 18px);
}
.workspace {
  top: 17px;
}
[data-block-panel='crafting'] .workspace {
  top: 16px;
  left: 29px;
  grid-template-columns: repeat(3, 18px);
}
[data-block-panel='processing'] .workspace {
  top: 16px;
  left: 55px;
  grid-template-columns: 18px;
  gap: 18px;
}
[data-block-panel='processing'] .workspace[data-size='1'] {
  top: 34px;
}
[data-block-panel='processing'] .workspace:is([data-size='3'], [data-size='4']) {
  left: 37px;
  top: 25px;
  grid-template-columns: repeat(2, 18px);
  gap: 0;
}
.output {
  grid-template-columns: 26px;
  top: 30px;
  left: 119px;
}
[data-block-panel='processing'] .output {
  left: 111px;
}
.bag {
  top: calc(83px + var(--extra-rows, 0px));
}
.bar {
  top: calc(141px + var(--extra-rows, 0px));
}
.scroll {
  max-height: 54px;
  overflow-y: auto;
  scrollbar-width: thin;
  width: 167px;
}
.slot {
  display: grid;
  position: relative;
  place-items: center;
  width: 18px;
  height: 18px;
}
.block-panel button.slot {
  padding: 0;
  border: 0;
  background: transparent;
  box-shadow: none;
  outline-offset: -1px;
}
.block-panel button.slot:is(:hover, .marked)::before {
  content: '';
  position: absolute;
  inset: 1px;
  background: #ffffff80;
}
.block-panel button.slot.marked {
  outline: 1px solid #ffdc66;
}
.slot > * {
  pointer-events: none;
}
.table-cursor {
  position: absolute;
  display: grid;
  place-items: center;
  z-index: 2;
  pointer-events: none;
  left: 148px;
  top: 46px;
  width: 18px;
  height: 18px;
  filter: drop-shadow(1px 1px 1px #0009);
}
.table-cursor abbr {
  color: white;
  font: bold 6px/7px sans-serif;
  text-align: center;
  text-shadow: 1px 1px #111;
  background: #332b31;
  padding: 1px 2px 5px;
  overflow-wrap: anywhere;
  width: 20px;
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
}
.output .slot {
  width: 26px;
  height: 26px;
}
.output .craft {
  position: absolute;
  inset: 0;
  border: 0;
  border-image: none !important;
  padding: 0;
  background: transparent !important;
  box-shadow: none !important;
}
.output .craft:enabled:hover {
  background: #ffffff75 !important;
}
.slot.ghost::after {
  position: absolute;
  content: '';
  inset: 1px;
  background: #ff000040;
}
.slot.ghost > * {
  opacity: 0.65;
}
.block-panel:not(.sheet) .slot {
  background: #8b8b8b;
  box-shadow:
    inset 1px 1px #373737,
    inset -1px -1px white;
}
.slot i,
.table-cursor i {
  background: center/contain no-repeat;
  width: 16px;
  height: 16px;
}
.slot abbr {
  display: grid;
  place-items: center;
  box-sizing: border-box;
  text-align: center;
  background: #625864;
  width: 16px;
  height: 16px;
  color: white;
  font: bold 7px/7px sans-serif;
  text-shadow: 1px 1px #222;
}
.slot abbr span {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  overflow-wrap: anywhere;
  text-wrap: balance;
}
/* Reserve a separate row for counts when an item has no icon. */
.slot abbr:has(+ b, + em) {
  font: bold 5px/5px sans-serif;
  padding-bottom: 6px;
}
.slot abbr:has(+ em) {
  padding: 6px 0 0;
}
.table-cursor b,
.slot b,
.slot em {
  position: absolute;
  bottom: 0;
  right: 1px;
  font: bold 8px/9px monospace;
  color: white;
  text-shadow: 1px 1px #353535;
}
.slot em {
  inset: 0 auto auto 1px;
  color: #75e4cf;
}
.slot abbr + :is(b, em) {
  font: bold 6px/7px monospace;
}
.arrow {
  position: absolute;
  left: 89px;
  top: 34px;
  width: 24px;
  height: 16px;
}
[data-block-panel='processing'] .arrow {
  left: 79px;
}
.block-panel:not(.sheet) .arrow::before,
.arrow i:not(.sprite)::before {
  content: '';
  position: absolute;
  inset: 0;
  background: #888;
  clip-path: polygon(4% 40%, 63% 40%, 63% 0, 96% 50%, 63% 100%, 63% 60%, 4% 60%);
}
.arrow i {
  position: absolute;
  inset: 0;
  clip-path: inset(0 calc(100% - var(--done)) 0 0);
}
.arrow i:not(.sprite)::before {
  background: white;
}
.arrow i.sprite {
  background: var(--pack-panel_progress) left top/24px 16px no-repeat;
}
.heat {
  position: absolute;
  top: 36px;
  left: 56px;
  width: 14px;
  height: 14px;
}
.block-panel:not(.sheet) .heat::before,
.heat i:not(.sprite)::before {
  content: '';
  position: absolute;
  inset: 0;
  background: #8b8b8b;
  clip-path: polygon(0 100%, 25% 20%, 42% 55%, 58% 0, 69% 60%, 88% 29%, 100% 100%);
}
.heat i {
  position: absolute;
  inset: 0;
  clip-path: inset(calc(100% - var(--fuel)) 0 0);
}
.heat i:not(.sprite)::before {
  background: linear-gradient(#e74710 35%, #ff931a 35% 70%, #ffe343 70%);
}
.heat i.sprite {
  background: var(--pack-panel_flame) left top/14px 14px no-repeat;
}
</style>
