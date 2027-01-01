<script setup lang="ts">
import { computed, nextTick, ref } from 'vue'
import { NButton, NIcon } from 'naive-ui'
import {
  ArrowForwardOutline,
  ArrowBackOutline,
  ChevronUpOutline,
  ChevronDownOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import type { Status } from './panel'
import { activate, packKey, packOrder, modList, type VisualKind } from './worldPacks'
import DefaultResource from './DefaultResource.vue'

type Option = { value: string; label: string; disabledReason?: string }
const { kind, status, selected, running, labels, disabled } = defineProps<{
  kind: VisualKind | 'mods'
  status: Status
  selected: string[]
  running: boolean
  disabled: boolean
  labels: Map<string, string>
}>()
const emit = defineEmits<{ 'update:selected': [values: string[]] }>()
const { t } = useI18n()
// The form owns the entire draft across tabs. Only its submit action writes to the server.
const draft = computed({
  get: () => packOrder(kind, selected),
  set: (keys: string[]) => emit('update:selected', packOrder(kind, keys)),
})
const options = computed<Option[]>(() => {
  const packs = kind === 'mods' ? modList(status) : status[kind]
  return packs.map((pack) => {
    const value = packKey(status, pack)
    return {
      value,
      label: labels.get(value) ?? value,
      disabledReason:
        running && 'compatible' in pack && !pack.compatible
          ? t('packages.incompatible')
          : undefined,
    }
  })
})
const columns = computed(() => {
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
  if (disabled) return
  if (active) draft.value = draft.value.filter((key) => key !== value)
  else draft.value = activate(kind, draft.value, value)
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
  const keys = [...draft.value]
  const value = keys[index]
  if (disabled || value === undefined || !keys[index + delta]) return
  keys.splice(index, 1)
  keys.splice(index + delta, 0, value)
  draft.value = keys
  nextTick(() =>
    lists.value?.querySelectorAll<HTMLButtonElement>('.active .toggle')[index + delta]?.focus(),
  )
}
</script>
<template>
  <div
    class="transfer"
    :class="kind"
    :data-testid="'transfer-' + kind"
    :aria-label="t('packages.' + kind)"
    role="group"
  >
    <div v-if="kind !== 'mods'" class="hint">
      <strong>{{ t('packages.' + kind) }}</strong>
      <p>{{ t(kind === 'resources' ? 'worlds.order' : 'worlds.shaderHint') }}</p>
    </div>
    <div class="columns" ref="lists">
      <section
        v-for="column in columns"
        :key="column.key"
        :class="column.key"
        :data-testid="'pack-' + column.key"
      >
        <h3 aria-live="polite">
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
              :disabled="disabled || !!item.disabledReason"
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
            <template v-if="column.active && kind === 'resources' && draft.length > 1">
              <NButton
                quaternary
                size="small"
                :disabled="disabled || index === 0"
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
                :disabled="disabled || index === draft.length - 1"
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
  </div>
</template>
<style scoped>
.hint {
  margin-bottom: 7px;
}
.hint p {
  font-size: 13px;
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
  min-height: min(14dvh, 140px);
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
  max-height: 27dvh;
  overflow: auto;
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
.mods ul {
  max-height: 48dvh;
}
@media (max-width: 560px) {
  .columns {
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }
  section {
    min-height: 0;
  }
  ul,
  .mods ul {
    max-height: 26dvh;
  }
  .toggle .n-icon {
    transform: rotate(90deg);
  }
  section p {
    padding: 12px;
  }
}
</style>
