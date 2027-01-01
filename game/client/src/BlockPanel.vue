<script lang="ts">
import type { Recipe, Stack, UiHost } from './ui/host'

export interface BlockPanelView {
  kind: 'crafting' | 'storage' | 'processing'
  block: string
  slots: (Stack | null)[]
  output: Stack | null
  backpack: (Stack | null)[]
  progress: number
}
</script>

<script setup lang="ts">
import { computed, nextTick, onMounted, ref, watch } from 'vue'
import RecipeBook, { recipeTexture, useRecipeGhost } from './RecipeBook.vue'
import { panelTexture } from './defaultTiles'
import { t } from './i18n'

// The host supplies the exact input stacks and settles a single craft on request.
const props = defineProps<{
  view: BlockPanelView
  ui: Pick<UiHost, 'name'>
  icons: Record<string, string>
  colors?: readonly string[]
  palette?: readonly string[]
  recipes?: Recipe[]
  preview?: { slots: (Stack | null)[]; output: Stack }
  chosen?: Recipe
  rejected?: boolean
}>()
const emit = defineEmits<{ close: []; choose: [recipe: Recipe]; craft: [] }>()
const closeButton = ref<HTMLButtonElement>()
const bookButton = ref<HTMLButtonElement>()
const panel = ref<HTMLElement>()
const craftButton = () => panel.value?.querySelector<HTMLButtonElement>('.output button')
const bookOpen = ref(false)
const texturedButton = recipeTexture('button')
const recipes = computed(() => (props.view.kind === 'crafting' ? props.recipes : undefined))
const ghost = useRecipeGhost(() => (recipes.value && !props.preview ? props.chosen : undefined))
const projection = computed(() => recipes.value && (props.preview ?? ghost.value))
const craftLabel = computed(() => {
  if (!projection.value) return t('blockPanel.output')
  const item = description(projection.value.output)
  return props.preview ? t('bag.craft', { item }) : t('bag.unavailable', { item })
})
function choose(recipe: Recipe) {
  emit('choose', recipe)
  if (recipe.available) nextTick(() => craftButton()?.focus())
}
watch(
  () => !!props.preview,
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
onMounted(() => nextTick(() => (bookButton.value ?? closeButton.value)?.focus()))
const sheet = computed(() => {
  const { kind, slots, backpack } = props.view
  const size = { crafting: 9, storage: 27, processing: 2 }
  return slots.length === size[kind] && backpack.length === 36 && panelTexture(kind)
})
const heading = computed(() => t(`blockPanel.${props.view.kind}`))
const groups = computed(() => {
  const { kind, backpack } = props.view
  const { slots, output } = projection.value ?? props.view
  const result = [{ id: 'workspace', title: heading.value, stacks: slots }]
  if (kind !== 'storage')
    result.push({ id: 'output', title: t('blockPanel.output'), stacks: [output] })
  if (backpack.length > 9)
    result.push({ id: 'bag', title: t('bag.backpack'), stacks: backpack.slice(9) })
  result.push({ id: 'bar', title: t('play.bar'), stacks: backpack.slice(0, 9) })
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
  targets[(next + targets.length) % targets.length]?.focus()
}
</script>

<template>
  <section
    ref="panel"
    class="block-panel survival-sheet"
    :class="{ sheet }"
    :data-block-panel="view.kind"
    :data-block="view.block"
    role="dialog"
    aria-modal="true"
    :aria-label="heading"
    :aria-describedby="recipes ? undefined : 'panel-readonly'"
    @keydown.tab.prevent="tab"
  >
    <header>
      <strong>{{ heading }}</strong>
      <span v-if="!recipes" id="panel-readonly">{{ t('blockPanel.readOnly') }}</span>
      <span v-else-if="rejected || ghost" class="notice" role="status">{{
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
      :class="['slots', group.id, { scroll: group.stacks.length > 27 }]"
      :data-panel-group="group.id"
      :data-size="group.stacks.length"
      :tabindex="group.stacks.length > 27 ? 0 : undefined"
    >
      <span
        v-for="(stack, i) in group.stacks"
        :key="i"
        class="slot"
        :class="{ ghost: ghost && stack && (group.id === 'workspace' || group.id === 'output') }"
        role="img"
        :aria-hidden="(recipes && group.id === 'output') || undefined"
        :aria-label="t('bag.slot', { group: group.title, index: i + 1, item: description(stack) })"
        :title="description(stack)"
      >
        <template v-if="stack">
          <i v-if="icons[stack.item]" :style="{ backgroundImage: icons[stack.item] }"></i>
          <abbr v-else :style="{ backgroundColor: colors?.[palette?.indexOf(stack.item) ?? -1] }">
            <span>{{ ui.name(stack.item) }}</span>
          </abbr>
          <b v-if="stack.count > 1">{{ stack.count }}</b>
          <em v-if="stack.durability !== undefined">{{ stack.durability }}</em>
        </template>
      </span>
      <button
        v-if="recipes && group.id === 'output'"
        type="button"
        :disabled="!preview"
        :aria-label="craftLabel"
        :title="craftLabel"
        @click="emit('craft')"
      ></button>
    </div>
    <span v-if="view.kind === 'crafting'" class="arrow" aria-hidden="true"></span>
    <template v-if="view.kind === 'processing'">
      <span v-if="view.slots.length === 2 && !sheet" class="heat" aria-hidden="true"></span>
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
/* Keep the first three rows, then splice in the inventory and hotbar at native pitch. */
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
  inset: 71px 0 0;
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
.block-panel:has(.recipe-toggle) button:focus,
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
  top: 72px;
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
  top: 83px;
}
.bar {
  top: 141px;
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
.output .slot {
  width: 26px;
  height: 26px;
}
.output button {
  position: absolute;
  inset: 0;
  border: 0;
  border-image: none !important;
  padding: 0;
  background: transparent !important;
  box-shadow: none !important;
}
.output button:enabled:hover {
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
.slot i {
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
  top: 37px;
  left: 57px;
  width: 12px;
  height: 12px;
  background: #8b8b8b;
  clip-path: polygon(0 100%, 25% 20%, 42% 55%, 58% 0, 69% 60%, 88% 29%, 100% 100%);
}
</style>
