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
} from 'naive-ui'
import {
  ShuffleOutline,
  FolderOpenOutline,
  CubeOutline,
  ColorPaletteOutline,
  SunnyOutline,
} from '@vicons/ionicons5'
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
  type VisualKind,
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
const transfer = ref<'mods' | VisualKind>()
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
  if (transfer.value === 'mods') transfer.value = undefined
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
function apply(values: string[]) {
  const kind = transfer.value
  if (kind && !(kind === 'mods' && locked.value)) choices[kind].value = values
  transfer.value = undefined
}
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
  if (blocked.value || !selection.value || transfer.value) return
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
    style="width: min(620px, 94vw); max-height: 92dvh; overflow: auto"
    :mask-closable="false"
    :close-on-esc="!busy && !transfer"
    :closable="!busy"
    :title="t('worlds.' + operation)"
    @update:show="emit('close')"
  >
    <NForm label-placement="top" :disabled="busy" @submit.prevent="submit">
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
            :input-props="{ 'aria-label': t('worlds.seed'), inputmode: 'numeric', required: true }"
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
      <div class="choices">
        <NButton
          data-testid="world-mods"
          :disabled="busy || locked"
          :secondary="!!mods.length"
          :type="mods.length ? 'primary' : 'default'"
          @click="transfer = 'mods'"
        >
          <template #icon
            ><NIcon><CubeOutline /></NIcon
          ></template>
          {{ mods.length ? t('worlds.modsActive', { count: mods.length }) : t('worlds.mods') }}
        </NButton>
        <NButton
          data-testid="world-resources"
          :disabled="busy"
          :secondary="!!resources.length"
          :type="resources.length ? 'primary' : 'default'"
          @click="transfer = 'resources'"
        >
          <template #icon
            ><NIcon><ColorPaletteOutline /></NIcon
          ></template>
          {{
            resources.length
              ? t('worlds.resourcesActive', { count: resources.length })
              : t('worlds.resources')
          }}
        </NButton>
        <NButton
          data-testid="world-shaders"
          :disabled="busy"
          :secondary="!!shaders.length"
          :type="shaders.length ? 'primary' : 'default'"
          @click="transfer = 'shaders'"
        >
          <template #icon
            ><NIcon><SunnyOutline /></NIcon
          ></template>
          {{
            shaders.length
              ? t('worlds.shadersActive', { count: shaders.length })
              : t('worlds.shaders')
          }}
        </NButton>
      </div>
      <div v-if="summary.length" class="selection" data-testid="pack-summary">
        <span v-for="item in summary" :key="item.key">{{ item.label ?? item.key }}</span>
      </div>
      <p v-if="locked" class="detail">{{ t('worlds.modsLocked') }} {{ t('packages.recheck') }}</p>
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
    </NForm>
  </NModal>
  <PackTransfer
    v-if="transfer"
    :labels="labels"
    :kind="transfer"
    :status="status"
    :selected="choices[transfer].value"
    :running="locked"
    @cancel="transfer = undefined"
    @apply="apply"
  />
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
.choices {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 12px;
}
.choices :deep(.n-button) {
  height: auto;
  min-height: 42px;
  white-space: normal;
  padding: 9px 12px;
}
.choices :deep(.n-button__content) {
  line-height: 1.45;
}
@media (max-width: 600px) {
  .choices {
    grid-template-columns: minmax(0, 1fr);
    gap: 8px;
  }
}
.n-form,
.archive {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 14px;
}
.archive {
  gap: 6px;
  overflow-wrap: anywhere;
}
</style>
