<script setup lang="ts">
import { computed, nextTick, onMounted, ref, shallowRef } from 'vue'
import type { Backpack, PersonalItems } from './checkpoint'
import type { Play } from './generated/gpu.js'
import { t } from './i18n'

type Stack = NonNullable<Backpack[number]>
type Address = ['backpack' | 'chest' | 'grid' | 'kiln', number]
interface View {
  items: PersonalItems
  nearby: number[]
  full: boolean
  progress: number
  output: Stack | null
}
const props = defineProps<{
  host: Play
  creative: boolean
  colors: string[]
  palette: readonly string[]
  usingPad: boolean
}>()
const emit = defineEmits<{ change: []; close: []; choose: [id: number] }>()
const read = (): View => JSON.parse(props.host.inventory_view())
const view = shallowRef(read())
const kiln = computed(() => view.value.items.workshop.kiln)
const groups = computed(() => ({
  backpack: view.value.items.backpack,
  chest: view.value.items.workshop.chest,
  grid: view.value.items.workshop.grid,
  kiln: kiln.value.slots,
}))
const source = ref<Address>()
const one = ref(false)
const blocked = ref(false)
const root = ref<HTMLElement>()
const query = ref('')
const showRecipes = ref(false)
const names = [
  'grass',
  'rock',
  'soil',
  'sand',
  'snow',
  'cedar',
  'leaves',
  'brick',
  'lamp',
  'slate',
  'pick',
  'plank',
  'resin',
  'jar',
] as const
function name(item: string) {
  const key = names.find((n) => item === 'craftverse:' + n)
  return key ? t(`play.${key}`) : t('bag.unknown', { id: item })
}
const choices = computed(() =>
  props.palette
    .map((item, id) => ({ id, label: name('craftverse:' + item) }))
    .filter(({ label }) => label.toLowerCase().includes(query.value.trim().toLowerCase())),
)
function color(stack: Stack) {
  return (
    props.colors[props.palette.findIndex((n) => stack.item === 'craftverse:' + n)] ??
    (stack.item === 'craftverse:plank' ? '#e5b171' : '#8cc9d6')
  )
}
function description(stack: Stack | null) {
  if (!stack) return t('bag.empty')
  const params = { name: name(stack.item), count: stack.count }
  return stack.durability === undefined
    ? t('bag.stack', params)
    : t('bag.tool', { ...params, value: stack.durability })
}
function run(action: unknown) {
  blocked.value = !props.host.inventory_action(JSON.stringify(action))
  source.value = undefined
  if (!blocked.value) {
    view.value = read()
    emit('change')
  }
}
function selected([group, i]: Address) {
  return source.value?.[0] === group && source.value[1] === i
}
function activate(to: Address, split = false, quick = false) {
  blocked.value = false
  if (quick) return run({ quick: to })
  if (selected(to)) {
    source.value = undefined
    return
  }
  if (source.value) return run({ move: { from: source.value, to, one: one.value || split } })
  if (groups.value[to[0]][to[1]]) {
    source.value = to
    one.value = split
  }
}
function key(e: KeyboardEvent) {
  if (e.code.startsWith('Arrow') && !(e.target instanceof HTMLInputElement && e.isTrusted)) {
    e.stopPropagation()
    const horizontal = e.code === 'ArrowLeft' || e.code === 'ArrowRight'
    const buttons = Array.from(root.value!.querySelectorAll<HTMLElement>('button:enabled,input'))
    const current = e.target as HTMLElement
    const index = buttons.indexOf(current)
    const step = e.code === 'ArrowDown' || e.code === 'ArrowRight' ? 1 : -1
    const y = current.getBoundingClientRect().top
    for (let n = 1; n < buttons.length; n++) {
      const next = buttons[(index + n * step + buttons.length) % buttons.length]!
      if (horizontal || next.getBoundingClientRect().top !== y) {
        next.focus()
        break
      }
    }
    e.preventDefault()
    return
  }
  if (e.target instanceof HTMLInputElement) return
  const slot = (e.target as HTMLElement).dataset.slot
  if (!slot) return
  const address = JSON.parse(slot) as Address
  if (e.code === 'KeyQ') run({ drop: address })
  else if (e.code === 'Space') activate(address, true)
  else if (e.code === 'Enter' && e.shiftKey) activate(address, false, true)
  else return
  e.preventDefault()
}
onMounted(() => nextTick(() => root.value?.querySelector<HTMLElement>('[data-slot]')?.focus()))
</script>
<template>
  <div class="inventory" ref="root" @keydown="key">
    <div class="top">
      <strong>{{ t('bag.title') }}</strong>
      <button class="quiet" @click="emit('close')">{{ t('play.back') }}</button>
    </div>
    <small>{{ t(usingPad ? 'bag.pad' : 'bag.keys') }}</small>
    <div class="layout">
      <section v-for="(slots, group) in groups" :key="group" :class="group">
        <div v-if="group === 'kiln'">
          <h3>{{ t('bag.kiln') }}</h3>
          <small>{{ t('bag.instructions') }}</small>
        </div>
        <h3 v-else>{{ t(`bag.${group}`) }}</h3>
        <div class="cells">
          <button
            v-for="(stack, i) in slots"
            :key="i"
            class="quiet cell"
            :data-slot="JSON.stringify([group, i])"
            :aria-pressed="selected([group, i])"
            :aria-label="
              t('bag.slot', {
                group: group === 'kiln' ? t(i === 0 ? 'bag.input' : 'bag.fuel') : t(`bag.${group}`),
                index: i + 1,
                item: description(stack),
              })
            "
            :title="description(stack)"
            @click="activate([group, i], false, $event.shiftKey)"
            @contextmenu.prevent="activate([group, i], true)"
          >
            <span v-if="group === 'kiln' && !stack">{{
              t(i === 0 ? 'bag.input' : 'bag.fuel')
            }}</span>
            <template v-if="stack">
              <i :style="{ color: color(stack) }"></i>
              <span>{{ name(stack.item) }}</span>
              <b>{{ stack.count }}</b>
              <em v-if="stack.durability !== undefined">{{ stack.durability }}</em>
            </template>
          </button>
        </div>
        <template v-if="group === 'kiln'">
          <div>
            <small>{{
              view.full ? t('bag.full') : t('bag.firing', { percent: view.progress })
            }}</small>
            <progress :value="view.progress" max="100" :aria-label="t('bag.kiln')"></progress>
          </div>
          <button class="collect" :disabled="!kiln.output" @click="run('collect')">
            {{
              kiln.output ? t('bag.collect', { item: description(kiln.output) }) : t('bag.output')
            }}
          </button>
        </template>
        <template v-if="group === 'grid'">
          <button class="craft" :disabled="!view.output" @click="run('craft')">
            {{
              view.output ? t('bag.craft', { item: description(view.output) }) : t('bag.noRecipe')
            }}
          </button>
          <button
            class="quiet recipes"
            :aria-expanded="showRecipes"
            @click="showRecipes = !showRecipes"
          >
            {{ t('bag.recipes') }}
          </button>
          <div v-if="showRecipes">
            <small v-for="key in ['recipe', 'stone', 'grass', 'lamp'] as const" :key="key">{{
              t(`bag.${key}`)
            }}</small>
          </div>
        </template>
      </section>
      <section class="tools">
        <div aria-live="polite" class="notice">
          <template v-if="source">{{
            t(one ? 'bag.single' : 'bag.moving', {
              item: description(groups[source[0]][source[1]]!),
            })
          }}</template>
          <template v-else-if="blocked">{{ t('bag.blocked') }}</template>
          <template v-else>{{ t('bag.select') }}</template>
        </div>
        <button class="quiet" :disabled="!source" @click="run({ quick: source })">
          {{ t('bag.quick') }}
        </button>
        <button class="quiet" :disabled="!source" @click="run({ drop: source })">
          {{ t('bag.drop') }}
        </button>
        <h3>{{ t('bag.ground') }}</h3>
        <small v-if="!view.nearby.length">{{ t('bag.clear') }}</small>
        <button v-for="i in view.nearby" :key="i" class="quiet" @click="run({ pickup: i })">
          {{ t('bag.pickup', { item: description(view.items.workshop.ground[i]!.stack) }) }}
        </button>
      </section>
      <section v-if="creative" class="catalog">
        <h3>{{ t('play.inventory') }}</h3>
        <input v-model="query" :aria-label="t('play.search')" :placeholder="t('play.search')" />
        <div class="choices">
          <button
            v-for="{ id, label } in choices"
            :key="id"
            class="quiet"
            @click="emit('choose', id)"
          >
            <i :style="{ color: colors[id] }"></i>{{ label }}
          </button>
        </div>
        <small v-if="!choices.length">{{ t('play.empty') }}</small>
      </section>
    </div>
  </div>
</template>
<style scoped>
.top {
  display: flex;
  justify-content: space-between;
  align-items: center;
  font-size: 22px;
}
.layout {
  display: grid;
  grid-template-columns: 6fr 2.4fr 3fr;
  gap: 12px 20px;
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
  grid-column: 2/-1;
}
.catalog {
  grid-row: 1;
  grid-column: 3;
}
h3 {
  color: #ffda87;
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
  grid-template-columns: repeat(6, minmax(0, 1fr));
  gap: 5px;
}
.grid .cells,
.choices {
  grid-template-columns: repeat(2, minmax(0, 1fr));
}
.inventory button {
  margin: 0;
  padding: 8px;
  font-size: 14px;
}
.inventory .cell {
  position: relative;
  height: 64px;
  padding: 3px;
  font-size: 11px;
  box-shadow:
    inset 0 2px #091827,
    inset 0 -2px #445d71;
}
.cell[aria-pressed='true'] {
  background: #466679;
  box-shadow: inset 0 0 0 3px #ffda87;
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
  top: 4px;
  right: 6px;
  font-size: 13px;
  text-shadow: 0 1px 3px black;
}
.cell em {
  right: auto;
  left: 5px;
  color: #75e4cf;
  font-style: normal;
}
i {
  display: block;
  width: 26px;
  height: 29px;
  margin: 3px auto;
  background:
    linear-gradient(30deg, #0003 33%, transparent 33%),
    linear-gradient(150deg, #fff4 33%, transparent 33%), currentColor;
  clip-path: polygon(50% 0, 100% 25%, 100% 75%, 50% 100%, 0 75%, 0 25%);
}
.choices i {
  display: inline-block;
  width: 14px;
  height: 16px;
  vertical-align: middle;
  margin: 0 6px 0 0;
}
.inventory .choices button {
  padding: 7px 2px;
  box-shadow: none;
  font-size: 13px;
}
input {
  box-sizing: border-box;
  width: 100%;
  margin-bottom: 6px;
  background: #09172b;
  border: 1px solid #647d90;
  color: inherit;
  padding: 8px;
}
.inventory .recipes {
  width: 100%;
  margin-bottom: 8px;
}
.grid small {
  margin-bottom: 6px;
}
.inventory .craft {
  width: 100%;
  margin: 10px 0;
}
.notice {
  margin: 10px 0;
  color: #ffda87;
}
.tools button {
  margin: 0 8px 6px 0;
}
.kiln {
  grid-column: 1/-1;
  grid-row: 3;
  display: grid;
  grid-template-columns: 2fr 158px 1fr 1fr;
  align-items: center;
  gap: 18px;
  border-top: 1px solid #39526b;
  padding: 12px 0 2px;
}
.kiln .cells {
  grid-template-columns: 1fr 1fr;
}
.kiln h3 {
  margin-top: 0;
}
progress {
  width: 100%;
  accent-color: #ffda87;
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
    grid-template-columns: 1fr 1fr;
  }
  .catalog {
    grid-column: 1/-1;
    grid-row: 3;
  }
  .choices {
    grid-template-columns: repeat(5, 1fr);
  }
}
</style>
