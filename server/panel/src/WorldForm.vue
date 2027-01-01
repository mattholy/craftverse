<script setup lang="ts">
import { ref, computed, watch } from 'vue'
import {
  NModal,
  NForm,
  NFormItem,
  NButton,
  NInput,
  NIcon,
  NAlert,
  NRadioButton,
  NRadioGroup,
  NTabs,
  NTab,
} from 'naive-ui'
import { ShuffleOutline, FolderOpenOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Slot, type Status } from './panel'
import PackTransfer from './PackTransfer.vue'
import {
  selectedMods,
  resolveMods,
  importedMods,
  modOptions,
  packKey,
  packOrder,
} from './worldPacks'

const { status, operation, world } = defineProps<{
  status: Status
  operation: 'create' | 'import' | 'edit'
  world?: Slot
}>()
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const { act, pending, uploads } = usePanel()
// Keep the edit baseline unchanged across SSE snapshots. The host checks it
// before saving so another administrator's updates cannot be overwritten.
const previous = world
const name = ref(previous?.name ?? '')
const seed = ref(status.seed)
const mode = ref('creative')
const baseline = previous ?? { profile: status.defaultProfile, mods: [] }
const initial = selectedMods(status, baseline)
const mods = ref([...initial])
const resources = ref([...(previous?.resources ?? [])])
const shaders = ref([...(previous?.shaders ?? [])])
const tabs = ['basic', 'mods', 'resources'] as const
const tab = ref<(typeof tabs)[number]>('basic')
function navigate(event: KeyboardEvent, index: number) {
  const next = {
    ArrowLeft: (index + tabs.length - 1) % tabs.length,
    ArrowRight: (index + 1) % tabs.length,
    Home: 0,
    End: tabs.length - 1,
  }[event.key]
  if (typeof next !== 'number') return
  event.preventDefault()
  tab.value = tabs[next]!
  document.getElementById('world-tab-' + tab.value)?.focus()
}
const choices = { mods, resources, shaders }
const labels = computed(() => {
  const names = new Map(modOptions(status).map((p) => [p.value, p.label]))
  for (const pack of [...status.resources, ...status.shaders])
    names.set(packKey(status, pack), pack.id + ' · ' + pack.version)
  for (const { target, version, info } of uploads.value) {
    const key = target + '@' + version
    const pin = names.get(key)
    if (pin && info.name !== target) names.set(key, info.name + ' · ' + pin)
  }
  return names
})
const summary = computed(() => {
  return (['mods', 'resources', 'shaders'] as const).flatMap((kind) =>
    packOrder(kind, choices[kind].value).map((key) => ({
      key,
      label: labels.value.get(key),
    })),
  )
})
const missing = computed(() => summary.value.some((item) => !item.label))
const locked = computed(() => !!previous && status.active === previous.id)
const full = computed(() => operation !== 'edit' && status.worlds.length >= 5)
const selection = computed(() => resolveMods(status, mods.value, baseline))
watch(locked, (running) => {
  if (!running) return
  mods.value = [...initial]
})
const picker = ref<HTMLInputElement>()
const archive = ref<File>()
const error = ref('')
const pins = ref<string[]>([])
const duplicate = computed(() =>
  status.worlds.some(
    (world) =>
      world.id !== previous?.id && world.name.toLowerCase() === name.value.trim().toLowerCase(),
  ),
)
const reading = ref(false)
const busy = computed(() => !!pending.value || reading.value)
const blocked = computed(
  () =>
    busy.value ||
    duplicate.value ||
    !name.value.trim() ||
    missing.value ||
    !selection.value ||
    full.value ||
    (operation === 'import' && !archive.value),
)
function randomSeed() {
  seed.value = crypto.getRandomValues(new BigUint64Array(1))[0]!.toString()
}
async function choose(event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  input.value = ''
  archive.value = undefined
  pins.value = []
  error.value = ''
  if (file.size > 64 * 1024 * 1024) {
    error.value = 'errors.archiveSize'
    return
  }
  reading.value = true
  try {
    // Preview only. The host verifies the full archive and its package lock.
    const length = new DataView(await file.slice(0, 4).arrayBuffer()).getUint32(0)
    if (length > 16 * 1024 * 1024 || length > file.size - 4) throw new Error()
    const header = JSON.parse(await file.slice(4, 4 + length).text())
    if (
      header.format !== 'CVWORLD/1' ||
      typeof header.preview?.name !== 'string' ||
      !Array.isArray(header.packages)
    )
      throw new Error()
    if (
      header.packages.length > 128 ||
      !header.packages.every(
        (p: { namespace: string; digest: string }) =>
          typeof p?.namespace === 'string' &&
          p.namespace.length <= 128 &&
          typeof p.digest === 'string',
      )
    )
      throw new Error()
    const ids = new Set<string>(header.packages.map((p: { namespace: string }) => p.namespace))
    pins.value = [...ids]
    if (!name.value.trim()) name.value = header.preview.name.slice(0, 48)
    mods.value = importedMods(status, header.packages)
    archive.value = file
  } catch {
    error.value = 'errors.archive'
  } finally {
    reading.value = false
  }
}
function encode(file: File) {
  return new Promise<string>((resolve, reject) => {
    const reader = new FileReader()
    reader.onerror = () => reject(reader.error)
    reader.onload = () => resolve(String(reader.result).split(',')[1]!)
    reader.readAsDataURL(file)
  })
}
async function submit() {
  if (blocked.value || !selection.value) return
  error.value = ''
  const common = {
    name: name.value.trim(),
    ...selection.value,
    resources: resources.value,
    shaders: shaders.value,
  }
  if (operation === 'edit') {
    if (previous && (await act('edit', { ...common, id: previous.id, previous }))) emit('close')
    return
  }
  if (operation === 'create') {
    if (!/^\d{1,20}$/.test(seed.value) || BigInt(seed.value) > 18446744073709551615n) {
      tab.value = 'basic'
      error.value = 'errors.seed'
      return
    }
    if (await act('create', { ...common, seed: BigInt(seed.value).toString(), mode: mode.value }))
      emit('close')
    return
  }
  if (!archive.value) return
  reading.value = true
  try {
    const file = await encode(archive.value)
    if (await act('import', { ...common, file })) emit('close')
  } catch {
    error.value = 'errors.archive'
  } finally {
    reading.value = false
  }
}
</script>
<template>
  <NModal
    :show="true"
    preset="card"
    style="width: min(880px, 96vw); max-height: 94dvh"
    :content-style="{ minHeight: 0, display: 'flex' }"
    :mask-closable="false"
    :close-on-esc="!busy"
    :closable="!busy"
    :title="t('worlds.' + operation)"
    @update:show="emit('close')"
  >
    <NForm label-placement="top" :disabled="busy" @submit.prevent="submit">
      <NTabs
        v-model:value="tab"
        type="segment"
        :aria-label="t('worlds.' + operation)"
        role="tablist"
      >
        <NTab
          v-for="(id, index) in tabs"
          :id="'world-tab-' + id"
          :key="id"
          :name="id"
          :data-testid="'world-' + id"
          role="tab"
          :aria-controls="'world-pane-' + id"
          :aria-selected="tab === id"
          :tabindex="tab === id ? 0 : -1"
          @keydown="navigate($event, index)"
          >{{ t('worlds.' + id) }}</NTab
        >
      </NTabs>
      <div class="body" :key="tab">
        <div role="tabpanel" :id="'world-pane-' + tab" :aria-labelledby="'world-tab-' + tab">
          <div v-if="tab === 'basic'" class="basic">
            <div v-if="operation === 'import'" class="archive">
              <input
                ref="picker"
                hidden
                type="file"
                accept=".cvworld"
                :aria-label="t('worlds.file')"
                @change="choose"
              />
              <NButton @click="picker?.click()" :disabled="busy"
                ><template #icon
                  ><NIcon><FolderOpenOutline /></NIcon></template
                >{{ t('worlds.file') }}</NButton
              >
              <strong v-if="archive">{{ archive.name }}</strong>
              <p v-if="pins.length">{{ t('worlds.pins') }} · {{ pins.join(', ') }}</p>
              <p>{{ t('worlds.importMode') }}</p>
              <p>{{ t('worlds.importCopy') }}</p>
            </div>
            <NFormItem
              :label="t('worlds.name')"
              required
              :show-feedback="duplicate"
              :validation-status="duplicate ? 'error' : undefined"
              :feedback="duplicate ? t('worlds.duplicate') : undefined"
            >
              <NInput
                v-model:value="name"
                :maxlength="48"
                :placeholder="t('worlds.nameHint')"
                show-count
                :input-props="{ 'aria-label': t('worlds.name'), required: true }"
              />
            </NFormItem>
            <template v-if="operation === 'create'">
              <NFormItem :label="t('worlds.seed')" required :show-feedback="false">
                <NInput
                  v-model:value="seed"
                  :placeholder="t('worlds.seed')"
                  :input-props="{
                    'aria-label': t('worlds.seed'),
                    inputmode: 'numeric',
                    required: true,
                  }"
                >
                  <template #suffix>
                    <NButton
                      text
                      :title="t('worlds.shuffle')"
                      :aria-label="t('worlds.shuffle')"
                      :disabled="busy"
                      @click="randomSeed"
                      ><NIcon size="20"><ShuffleOutline /></NIcon
                    ></NButton>
                  </template>
                </NInput>
              </NFormItem>
              <NFormItem :label="t('worlds.mode')" :show-feedback="false">
                <NRadioGroup v-model:value="mode" :aria-label="t('worlds.mode')">
                  <NRadioButton value="creative">{{ t('worlds.creative') }}</NRadioButton>
                  <NRadioButton value="survival">{{ t('worlds.survival') }}</NRadioButton>
                </NRadioGroup>
              </NFormItem>
            </template>
            <div v-if="summary.length" class="selection" data-testid="pack-summary">
              <span v-for="item in summary" :key="item.key">{{ item.label ?? item.key }}</span>
            </div>
          </div>
          <div v-else class="packs">
            <p v-if="locked && tab === 'mods'">{{ t('worlds.modsLocked') }}</p>
            <p v-else>{{ t('transfer.versions') }}</p>
            <PackTransfer
              v-for="kind in tab === 'mods'
                ? (['mods'] as const)
                : (['resources', 'shaders'] as const)"
              :key="kind"
              :kind="kind"
              :status="status"
              :labels="labels"
              :running="locked"
              :disabled="busy || (locked && kind === 'mods')"
              v-model:selected="choices[kind].value"
            />
            <p v-if="locked && tab === 'resources'" class="detail">{{ t('packages.recheck') }}</p>
          </div>
        </div>
      </div>
      <footer>
        <NAlert v-if="error || full || missing || !selection" type="error" role="alert">
          {{
            t(
              error ||
                (full ? 'errors.worldLimit' : missing ? 'errors.missing' : 'worlds.invalidMods'),
            )
          }}
        </NAlert>
        <div class="row" style="justify-content: flex-end">
          <NButton :disabled="busy" @click="emit('close')">{{ t('common.cancel') }}</NButton>
          <NButton type="primary" attr-type="submit" :loading="busy" :disabled="blocked">
            {{
              t(
                operation === 'edit'
                  ? 'common.apply'
                  : operation === 'create'
                    ? 'worlds.submitCreate'
                    : 'worlds.submitImport',
              )
            }}
          </NButton>
        </div>
      </footer>
    </NForm>
  </NModal>
</template>
<style scoped>
.selection {
  display: flex;
  flex-wrap: wrap;
  gap: 6px;
  max-height: 18dvh;
  overflow: auto;
}
.selection span {
  border-radius: 5px;
  padding: 3px 8px;
  font-size: 13px;
  overflow-wrap: anywhere;
  background: #e6f3ed;
  color: #176249;
}
.n-form {
  display: grid;
  width: 100%;
  grid-template-columns: minmax(0, 1fr);
  grid-template-rows: auto minmax(0, 1fr) auto;
  gap: 16px;
}
.n-form :deep([role='tab']) {
  white-space: normal;
  text-align: center;
  text-wrap: balance;
  overflow-wrap: anywhere;
}
.n-form :deep([role='tab']:focus-visible) {
  outline: 2px solid #167153;
  outline-offset: -2px;
}
.body {
  overflow-y: auto;
  overscroll-behavior: contain;
  min-height: 0;
}
.basic,
.packs,
footer,
.archive {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 14px;
}
.basic {
  max-width: 570px;
  margin-inline: auto;
  padding: 6px 3px;
}
.packs {
  padding-right: 4px;
}
.archive {
  gap: 6px;
  overflow-wrap: anywhere;
}
</style>
