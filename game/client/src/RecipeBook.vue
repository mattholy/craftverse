<script lang="ts">
import { computed, onBeforeUnmount, ref, watch } from 'vue'
import type { Recipe, Stack } from './ui/host'

export function recipeTexture(key: 'button' | 'sheet') {
  return !!document.documentElement.style.getPropertyValue('--pack-recipe_' + key)
}

// Keep cycling tag alternatives even when the host refreshes the same selection.
export function useRecipeGhost(source: () => Recipe | undefined) {
  const frame = ref(0)
  let timer: number | undefined
  watch(
    () => source()?.id,
    () => {
      window.clearInterval(timer)
      frame.value = 0
      if (source()?.inputs.some((input) => input && input.items.length > 1))
        timer = window.setInterval(() => frame.value++, 1000)
    },
    { immediate: true },
  )
  onBeforeUnmount(() => window.clearInterval(timer))
  return computed(() => {
    const ghost = source()
    if (!ghost) return
    const slots = ghost.inputs.map<Stack | null>(
      (cell) => cell && { item: cell.items[frame.value % cell.items.length]!, count: cell.count },
    )
    return { slots, output: ghost.output }
  })
}
</script>

<script setup lang="ts">
import { t } from './i18n'

const props = defineProps<{
  recipes: Recipe[]
  icons: Record<string, string>
  name: (id: string) => string
  ghost?: Recipe
  selected?: string
}>()
const emit = defineEmits<{ choose: [recipe: Recipe] }>()
const sheet = recipeTexture('sheet')
const categories = ['allRecipes', 'building', 'equipment', 'misc'] as const
const active = ref<(typeof categories)[number]>('allRecipes')
const query = ref('')
const available = ref(false)
const page = ref(0)
const perPage = 20
const tabs = computed(() =>
  categories.filter((tab) => tab === 'allRecipes' || props.recipes.some((r) => r.category === tab)),
)
const filtered = computed(() => {
  const q = query.value.trim().toLowerCase()
  return props.recipes.filter(
    (r) =>
      (!available.value || r.available) &&
      (active.value === 'allRecipes' || r.category === active.value) &&
      [r.output.item, props.name(r.output.item)].some((text) => text.toLowerCase().includes(q)),
  )
})
const pages = computed(() => Math.ceil(filtered.value.length / perPage))
watch([active, query, available], () => (page.value = 0))
watch(pages, (n) => (page.value = Math.max(0, Math.min(page.value, n - 1))))
const entries = computed(() =>
  filtered.value.slice(page.value * perPage, (page.value + 1) * perPage),
)
const ghostGrid = useRecipeGhost(() => props.ghost)
const preview = computed(() => ghostGrid.value?.slots.concat(ghostGrid.value.output))
function title(recipe: Recipe) {
  const item = props.name(recipe.output.item)
  return recipe.available ? item : t('bag.unavailable', { item })
}
</script>
<template>
  <section class="recipe-book" :class="{ plain: !sheet }" :aria-label="t('bag.recipeBook')">
    <div class="book-tabs">
      <button
        v-for="tab in tabs"
        :key="tab"
        :aria-label="t(`bag.${tab}`)"
        :title="t(`bag.${tab}`)"
        :aria-pressed="active === tab"
        @click="active = tab"
      >
        <span v-if="sheet" :class="tab"></span>
        <template v-else>{{ t(`bag.${tab}`) }}</template>
      </button>
    </div>
    <input
      type="search"
      v-model="query"
      :placeholder="t('bag.recipeSearch')"
      :aria-label="t('bag.recipeSearch')"
      maxlength="64"
      autocomplete="off"
      @keydown.escape.prevent.stop="query = ''"
    />
    <button
      class="filter"
      :aria-pressed="available"
      :aria-label="t('bag.craftable')"
      :title="t(available ? 'bag.allRecipes' : 'bag.craftable')"
      @click="available = !available"
    >
      {{ sheet ? '' : '✓' }}
    </button>
    <div class="results">
      <button
        v-for="recipe in entries"
        :key="recipe.id"
        :class="{ available: recipe.available }"
        :aria-current="selected === recipe.id || undefined"
        :title="title(recipe)"
        :aria-label="title(recipe)"
        @click="emit('choose', recipe)"
      >
        <span
          v-if="icons[recipe.output.item]"
          :style="{ backgroundImage: icons[recipe.output.item] }"
        ></span>
        <small v-else>{{ name(recipe.output.item) }}</small>
      </button>
    </div>
    <div v-if="pages > 1" class="pages">
      <button class="previous" :disabled="!page" :aria-label="t('bag.previous')" @click="page--">
        {{ sheet ? '' : '◀' }}
      </button>
      {{ page + 1 }}/{{ pages }}
      <button
        class="next"
        :disabled="page + 1 === pages"
        :aria-label="t('bag.next')"
        @click="page++"
      >
        {{ sheet ? '' : '▶' }}
      </button>
    </div>
  </section>
  <div class="ghost-grid" v-if="preview">
    <div v-for="(stack, i) in preview" :key="i">
      <div
        v-if="stack"
        class="ghost"
        role="img"
        :aria-label="t('bag.stack', { name: name(stack.item), count: stack.count })"
      >
        <span v-if="icons[stack.item]" :style="{ backgroundImage: icons[stack.item] }"></span>
        <small v-else>{{ name(stack.item).slice(0, 2) }}</small>
        <b v-if="stack.count > 1">{{ stack.count }}</b>
      </div>
    </div>
  </div>
</template>
<style scoped>
.recipe-book {
  position: absolute;
  left: -151px;
  top: -1px;
  width: 149px;
  height: 167px;
  background: var(--pack-recipe_sheet) left top/256px 256px no-repeat;
}
.recipe-book button {
  position: relative;
  display: grid;
  place-items: center;
  margin: 0;
  padding: 0 !important;
  min-width: 0;
  min-height: 0;
  box-shadow: none;
  border: 0 !important;
  border-image: none !important;
  background: var(--sprite) center/100% 100% no-repeat !important;
}
.plain {
  background: #524e50;
  box-shadow:
    inset 0 0 0 1px #161616,
    inset 2px 2px #918889,
    inset -2px -2px #2d2b2e;
}
.recipe-book.plain button {
  background: #706b69 !important;
  font: 7px/8px sans-serif;
  overflow-wrap: anywhere;
  text-shadow: 1px 1px #222;
  box-shadow:
    inset 1px 1px #aaa,
    inset -1px -1px #313034;
}
.recipe-book.plain .results button:not(.available) {
  background: #824948 !important;
}
.recipe-book.plain button[aria-pressed='true'] {
  background: #537047 !important;
}
.recipe-book.plain input {
  background: #202020;
}
.recipe-book small,
.ghost small {
  overflow: hidden;
  overflow-wrap: anywhere;
  font: bold 7px/7px sans-serif;
  text-shadow: 1px 1px #222;
  color: white;
  max-width: 23px;
  max-height: 21px;
}
.recipe-book button[aria-current='true'] {
  outline: 1px solid #ffdc66;
  outline-offset: -2px;
}
.recipe-book :is(button, input):focus,
.recipe-book.plain button:hover {
  outline: 1px solid white;
  outline-offset: -1px;
}
.recipe-book span,
.ghost span {
  display: block;
  width: 16px;
  height: 16px;
  background: center/contain no-repeat;
}
.book-tabs {
  position: absolute;
  left: -30px;
  top: 4px;
  display: grid;
}
.book-tabs button {
  width: 35px;
  height: 27px;
  --sprite: var(--pack-recipe_tab);
}
.book-tabs button[aria-pressed='true'] {
  --sprite: var(--pack-recipe_tab_selected);
}
.book-tabs .allRecipes {
  background-image: var(--pack-compass);
}
.book-tabs .building {
  background-image: var(--pack-recipe_brick);
}
.book-tabs .equipment {
  background-image: var(--pack-recipe_tool);
}
.book-tabs .misc {
  width: 24px;
  background:
    var(--pack-recipe_bucket) left/16px no-repeat,
    var(--pack-recipe_apple) right/16px no-repeat;
}
.recipe-book input {
  position: absolute;
  left: 27px;
  top: 14px;
  width: 81px;
  height: 14px;
  box-sizing: border-box;
  border: 1px solid transparent;
  border-image: var(--pack-text) 1 fill;
  background: transparent;
  padding: 0 3px;
  font: 8px/10px sans-serif;
  color: white;
  outline: none;
}
.recipe-book input:focus {
  border-image-source: var(--pack-textFocus);
}
.recipe-book input::placeholder {
  color: #aaa;
  font-style: italic;
}
.recipe-book .filter {
  position: absolute;
  left: 112px;
  top: 13px;
  width: 26px;
  height: 16px;
  --sprite: var(--pack-recipe_filter_disabled);
}
.filter:is(:hover, :focus-visible) {
  --sprite: var(--pack-recipe_filter_disabled_highlighted);
}
.filter[aria-pressed='true'] {
  --sprite: var(--pack-recipe_filter_enabled);
}
.filter[aria-pressed='true']:is(:hover, :focus-visible) {
  --sprite: var(--pack-recipe_filter_enabled_highlighted);
}
.results {
  position: absolute;
  top: 32px;
  left: 13px;
  display: grid;
  grid-template-columns: repeat(5, 25px);
}
.results button {
  width: 25px;
  height: 25px;
  --sprite: var(--pack-recipe_slot_uncraftable);
}
.results button.available {
  --sprite: var(--pack-recipe_slot_craftable);
}
.results button:is(:hover, :focus-visible)::after {
  content: '';
  position: absolute;
  inset: 0;
  background: var(--pack-recipe_slot_highlight_front) center/contain no-repeat;
}
.pages {
  position: absolute;
  top: 139px;
  left: 37px;
  right: 37px;
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 8px;
  color: white;
}
.pages button {
  width: 12px;
  height: 17px;
}
.pages button:disabled {
  visibility: hidden;
}
.previous {
  --sprite: var(--pack-recipe_page_backward);
}
.next {
  --sprite: var(--pack-recipe_page_forward);
}
.previous:is(:hover, :focus-visible) {
  --sprite: var(--pack-recipe_page_backward_highlighted);
}
.next:is(:hover, :focus-visible) {
  --sprite: var(--pack-recipe_page_forward_highlighted);
}
.ghost-grid {
  position: absolute;
  left: 98px;
  top: 18px;
  display: grid;
  grid-template-columns: 18px 18px;
  grid-template-rows: 18px 18px;
  z-index: 1;
  pointer-events: none;
}
.ghost-grid > div:last-child {
  position: absolute;
  left: 56px;
  top: 10px;
}
.ghost {
  position: relative;
  width: 16px;
  height: 16px;
  background: #ff000040;
}
.ghost span {
  opacity: 0.65;
}
.ghost b {
  position: absolute;
  right: 1px;
  bottom: 0;
  font: bold 8px monospace;
  color: white;
  text-shadow: 1px 1px black;
}
</style>
