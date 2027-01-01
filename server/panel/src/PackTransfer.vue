<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { NButton, NIcon, NModal } from 'naive-ui'
import {
  ArrowForwardOutline,
  ArrowBackOutline,
  ChevronUpOutline,
  ChevronDownOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import type { Status } from './panel'
import { packOrder, modOptions, type VisualKind } from './worldPacks'
import DefaultResource from './DefaultResource.vue'

type Option = { value: string; label: string; disabledReason?: string }
const { kind, status, selected, running, saving, confirmText } = defineProps<{
  kind: VisualKind | 'mods'
  status: Status
  selected: string[]
  running: boolean
  saving?: boolean
  confirmText?: string
}>()
const emit = defineEmits<{ cancel: []; apply: [values: string[]] }>()
const { t } = useI18n()
// Keep changes local to this dialog until explicitly confirmed.
const draft = ref(packOrder(kind, selected))
const options = computed<Option[]>(() => {
  if (kind === 'mods') return modOptions(status)
  return status[kind].map((pack) => ({
    label: pack.id + ' · ' + pack.version,
    value: pack.id,
    disabledReason:
      running && 'compatible' in pack && !pack.compatible ? t('packages.incompatible') : undefined,
  }))
})
const columns = computed(() => {
  const labels = new Map(options.value.map(({ value, label }) => [value, label]))
  return [
    {
      active: false,
      key: 'available',
      items: options.value.filter((option) => !draft.value.includes(option.value)),
    },
    {
      active: true,
      key: 'active',
      items: draft.value.map((value): Option => ({ value, label: labels.get(value) ?? value })),
    },
  ]
})
const lists = ref<HTMLElement>()
async function toggle(value: string, active: boolean, index: number) {
  if (active) draft.value.splice(index, 1)
  else if (kind === 'shaders') draft.value = [value]
  else if (kind === 'resources') draft.value.unshift(value)
  else draft.value.push(value)
  await nextTick()
  // The moved button no longer exists. Keep keyboard focus in the same
  // column until empty, then follow the selected item to its new column.
  const same = lists.value?.querySelectorAll<HTMLButtonElement>(
    active ? '.active .toggle' : '.available .toggle:enabled',
  )
  const target =
    same?.[Math.min(index, same.length - 1)] ??
    Array.from(lists.value?.querySelectorAll<HTMLButtonElement>('.toggle') ?? []).find(
      (button) => button.parentElement?.dataset.value === value,
    )
  target?.focus()
}
function move(index: number, delta: -1 | 1) {
  const value = draft.value[index]
  if (value === undefined || !draft.value[index + delta]) return
  draft.value.splice(index, 1)
  draft.value.splice(index + delta, 0, value)
}
</script>
<template>
  <NModal
    :show="true"
    preset="card"
    style="width: min(760px, 96vw); max-height: 94dvh; overflow: auto"
    :title="t('worlds.' + kind)"
    :mask-closable="false"
    :closable="!saving"
    :close-on-esc="!saving"
    @update:show="emit('cancel')"
  >
    <p v-if="kind !== 'mods'" class="hint">
      {{ t(kind === 'resources' ? 'worlds.order' : 'worlds.shaderHint') }}
    </p>
    <div class="columns" ref="lists" :inert="!!saving">
      <section
        v-for="column in columns"
        :key="column.key"
        :class="column.key"
        :data-testid="'pack-' + column.key"
      >
        <h3>
          {{ t('transfer.' + column.key) }}<span>{{ column.items.length }}</span>
        </h3>
        <p v-if="!column.items.length && !(column.active && kind === 'resources')">
          {{
            t(column.active ? 'transfer.none' : options.length ? 'transfer.empty' : 'worlds.none')
          }}
        </p>
        <ul v-else :aria-label="t('transfer.' + column.key)">
          <li v-for="(item, index) in column.items" :key="item.value" :data-value="item.value">
            <button
              type="button"
              class="toggle"
              :disabled="!!item.disabledReason"
              :title="item.disabledReason"
              :aria-label="
                t(column.active ? 'transfer.remove' : 'transfer.add', { name: item.label })
              "
              @click="toggle(item.value, column.active, index)"
            >
              <NIcon v-if="column.active"><ArrowBackOutline /></NIcon>
              <span
                >{{ item.label
                }}<small v-if="item.disabledReason">{{ item.disabledReason }}</small></span
              >
              <NIcon v-if="!column.active"><ArrowForwardOutline /></NIcon>
            </button>
            <template v-if="column.active && draft.length > 1">
              <NButton
                quaternary
                size="small"
                :disabled="index === 0"
                :aria-label="t('transfer.up', { name: item.label })"
                @click="move(index, -1)"
              >
                <template #icon
                  ><NIcon><ChevronUpOutline /></NIcon
                ></template>
              </NButton>
              <NButton
                quaternary
                size="small"
                :disabled="index === draft.length - 1"
                :aria-label="t('transfer.down', { name: item.label })"
                @click="move(index, 1)"
              >
                <template #icon
                  ><NIcon><ChevronDownOutline /></NIcon
                ></template>
              </NButton>
            </template>
          </li>
          <DefaultResource v-if="column.active && kind === 'resources'" />
        </ul>
      </section>
    </div>
    <p v-if="running && kind !== 'mods'" class="detail">{{ t('packages.recheck') }}</p>
    <div class="row actions">
      <NButton data-testid="pack-cancel" :disabled="saving" @click="emit('cancel')">{{
        t('common.cancel')
      }}</NButton>
      <NButton
        data-testid="pack-confirm"
        type="primary"
        :loading="saving"
        @click="emit('apply', packOrder(kind, draft))"
        >{{ confirmText ?? t('transfer.confirm') }}</NButton
      >
    </div>
  </NModal>
</template>
<style scoped>
.hint {
  margin-bottom: 12px;
}
.columns {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 14px;
}
section {
  border: 1px solid #dce6e0;
  border-radius: 10px;
  overflow: hidden;
  min-height: min(32dvh, 240px);
}
h3 {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  margin: 0;
  padding: 10px 14px;
  font-weight: 600;
  font-size: 14px;
  background: #f4f7f6;
}
.active h3 {
  color: #176249;
  background: #e6f3ed;
}
h3 span {
  font-variant-numeric: tabular-nums;
}
section p {
  text-align: center;
  padding: 24px 12px;
}
ul {
  list-style: none;
  margin: 0;
  padding: 6px;
  max-height: 42dvh;
  overflow: auto;
  overscroll-behavior: contain;
}
li[data-value] {
  display: flex;
  align-items: center;
  padding-right: 3px;
  border-radius: 7px;
}
li[data-value]:hover,
li[data-value]:focus-within {
  background: #f3f8f5;
}
.toggle {
  border: none;
  background: none;
  font: inherit;
  color: inherit;
  display: flex;
  align-items: center;
  gap: 10px;
  padding: 11px 9px;
  text-align: left;
  cursor: pointer;
  min-width: 0;
  flex: 1;
  border-radius: 7px;
}
.toggle:disabled {
  cursor: not-allowed;
  color: #75837d;
}
.toggle:disabled .n-icon {
  visibility: hidden;
}
.toggle small {
  display: block;
}
.toggle:focus-visible {
  outline: 2px solid #167153;
  outline-offset: -2px;
}
.toggle span {
  overflow-wrap: anywhere;
  flex: 1;
}
.toggle .n-icon {
  flex: none;
  color: #167153;
  font-size: 18px;
}
.detail {
  margin-top: 8px;
}
.actions {
  justify-content: flex-end;
  margin-top: 20px;
}
@media (max-width: 560px) {
  .columns {
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }
  section {
    min-height: 0;
  }
  ul {
    max-height: 24dvh;
  }
  .toggle .n-icon {
    transform: rotate(90deg);
  }
  section p {
    padding: 12px;
  }
}
</style>
