<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, onMounted, ref, shallowRef } from 'vue'
import FieldMap from './FieldMap.vue'
import UiPanel from './ui/UiPanel.vue'
import type { UiHost, Stack, View } from './ui/host'
import type { Group } from './ui/registry'
import type { Play } from './generated/gpu.js'
import { t } from './i18n'

type Address = [Group, number]
const props = defineProps<{
  host: Play
  ui: UiHost
  creative: boolean
  hotbar: number[]
  active: number
  colors: string[]
  icons: (string | undefined)[]
  palette: readonly string[]
  usingPad: boolean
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
  chest: view.value.items.workshop.chest,
  grid: view.value.items.workshop.grid,
  kiln: kiln.value.slots,
}))
const source = ref<Address>()
const one = ref(false)
const blocked = ref(false)
const root = ref<HTMLElement>()
const query = ref('')
const panels = [...props.ui.registry.list('inventory'), ...props.ui.registry.list('container')]
onBeforeUnmount(props.ui.attach({ read: () => view.value, describe: description, send: run }))
const name = props.ui.name
const choices = computed(() =>
  props.palette
    .map((item, id) => ({ id, item, label: name(item) }))
    .filter(({ item, label }) =>
      [item, label].some((value) => value.toLowerCase().includes(query.value.trim().toLowerCase())),
    ),
)
function itemStyle(stack: Stack) {
  const i = props.palette.indexOf(stack.item)
  return { color: props.colors[i] ?? '#8cc9d6', backgroundImage: props.icons[i] }
}
function description(stack: Stack | null) {
  if (!stack) return t('bag.empty')
  const params = { name: name(stack.item), count: stack.count }
  return stack.durability === undefined
    ? t('bag.stack', params)
    : t('bag.tool', { ...params, value: stack.durability })
}
function mapChanged() {
  source.value = undefined
  view.value = read()
  emit('change')
}
function run(action: unknown) {
  blocked.value = props.host.command(epoch, JSON.stringify(action)) !== 'ok'
  source.value = undefined
  if (!blocked.value) {
    view.value = read()
    props.ui.updateCapacity(view.value.items.backpack)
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
  if (props.creative && /^Digit[1-9]$/.test(e.code) && !(e.target instanceof HTMLInputElement)) {
    const slot = Number(e.code.slice(-1)) - 1
    const choice = root.value?.querySelector<HTMLElement>(
      '.choices button:hover,.choices button:focus',
    )
    if (choice) emit('choose', Number(choice.dataset.choice), slot)
    else emit('select', slot)
    e.preventDefault()
    return
  }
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
    <small class="guide">{{ t(usingPad ? 'bag.pad' : 'bag.keys') }}</small>
    <FieldMap :host="host" :label="ui.dimension" @change="mapChanged" />
    <div class="layout">
      <UiPanel v-for="panel in panels" :key="panel.id" :panel="panel" v-slot="{ group, columns }">
        <div
          class="cells"
          :class="{ split: !creative && group === 'backpack' }"
          :style="{ '--columns': columns }"
        >
          <button
            v-for="(stack, i) in groups[group]"
            :key="i"
            class="quiet cell"
            :class="{ hand: group === 'backpack' && !creative && i < 9 }"
            :data-slot="JSON.stringify([group, i])"
            :aria-pressed="selected([group, i])"
            :aria-label="
              t('bag.slot', {
                group: group === 'kiln' ? ui.slotLabel(i) : t(`bag.${group}`),
                index: i + 1,
                item: description(stack),
              })
            "
            :title="description(stack)"
            @click="activate([group, i], false, $event.shiftKey)"
            @contextmenu.prevent="activate([group, i], true)"
          >
            <span v-if="group === 'kiln' && !stack">{{ ui.slotLabel(i) }}</span>
            <template v-if="stack">
              <i v-if="icons[palette.indexOf(stack.item)]" :style="itemStyle(stack)"></i>
              <abbr
                v-else
                :style="{ background: colors[palette.indexOf(stack.item)] ?? '#5e5260' }"
                >{{ name(stack.item).slice(0, 2) }}</abbr
              >
              <span class="item-name">{{ name(stack.item) }}</span>
              <b>{{ stack.count }}</b>
              <em v-if="stack.durability !== undefined">{{ stack.durability }}</em>
            </template>
          </button>
        </div>
      </UiPanel>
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
        <button
          v-if="view.vitals && source?.[0] === 'backpack' && view.edible[source[1]]"
          class="quiet eat"
          @click="run({ eat: source[1] })"
        >
          {{ t('survival.eat') }}
        </button>
        <button
          v-if="life && source?.[0] === 'backpack' && view.wearable[source[1]]"
          class="quiet equip"
          @click="run({ equip: source[1] })"
        >
          {{ t('survival.equip') }}
        </button>
        <button v-if="life?.gear" class="quiet unequip" @click="run('unequip')">
          {{ t('survival.unequip', { name: name(life.gear.item) }) }}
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
        <button class="quiet" :disabled="!source" @click="run({ quick: source })">
          {{ t('bag.quick') }}
        </button>
        <button class="quiet" :disabled="!source" @click="run({ drop: source })">
          {{ t('bag.drop') }}
        </button>
        <small v-for="(hint, index) in ui.extraHints()" :key="index">{{ hint }}</small>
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
            :data-choice="id"
            :title="label"
            class="quiet cell"
            @click="emit('choose', id)"
          >
            <i :style="{ color: colors[id], backgroundImage: icons[id] }"></i
            ><span class="item-name">{{ label }}</span>
          </button>
        </div>
        <small v-if="!choices.length">{{ t('play.empty') }}</small>
      </section>
    </div>
    <div v-if="creative" class="quickbar" role="group" :aria-label="t('play.bar')">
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
        <i :style="{ color: colors[id], backgroundImage: icons[id] }"></i><b>{{ i + 1 }}</b>
      </button>
    </div>
  </div>
</template>
<style scoped>
.top {
  position: sticky;
  top: -20px;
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
.cells.split {
  grid-template-columns: repeat(9, minmax(0, 1fr));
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
.session:not([data-theme]) .inventory :deep(.sheet),
.session:not([data-theme]) .inventory :deep(.sheet small) {
  color: #fff;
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
@media (min-width: 861px) {
  .inventory {
    position: relative;
  }
  .guide {
    padding-right: 128px;
    min-height: 28px;
  }
  .atlas > :deep(button:first-child) {
    position: absolute;
    right: 0;
    top: 46px;
    font-size: 14px;
    padding: 6px 10px;
  }
  .layout:not(:has(.catalog)) .grid {
    display: grid;
    grid-template-columns: minmax(90px, 1fr) minmax(90px, 1.3fr);
    gap: 4px 12px;
  }
  .layout:not(:has(.catalog)) .grid :deep(h3),
  .layout:not(:has(.catalog)) .grid :deep(small) {
    grid-column: 1/-1;
  }
  .layout:not(:has(.catalog)) .grid .cells {
    grid-row: 2/4;
  }
  .layout:not(:has(.catalog)) .grid :deep(button.craft),
  .layout:not(:has(.catalog)) .grid :deep(button.recipes) {
    margin: 0;
  }
}
</style>
