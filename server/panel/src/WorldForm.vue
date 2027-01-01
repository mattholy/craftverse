<script setup lang="ts">
import { ref, computed } from 'vue'
import {
  NModal,
  NForm,
  NFormItem,
  NButton,
  NInput,
  NIcon,
  NAlert,
  NSelect,
  NRadioButton,
  NRadioGroup,
} from 'naive-ui'
import { ShuffleOutline, FolderOpenOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Status } from './panel'

const { status, operation } = defineProps<{ status: Status; operation: 'create' | 'import' }>()
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const { act, pending } = usePanel()
const name = ref('')
const profile = ref(status.defaultProfile ?? status.profiles[0]?.id)
const seed = ref(status.seed)
const mode = ref('creative')
const mods = ref<string[]>([])
const resources = ref<string[]>([])
const picker = ref<HTMLInputElement>()
const archive = ref<File>()
const error = ref('')
const pins = ref<string[]>([])
const duplicate = computed(() =>
  status.worlds.some((slot) => slot.name.toLowerCase() === name.value.trim().toLowerCase()),
)
const reading = ref(false)
const busy = computed(() => !!pending.value || reading.value)
const profiles = computed(() => status.profiles.map(({ id }) => ({ label: id, value: id })))
const option = ({ id, version }: { id: string; version: string }) => ({
  label: id + ' · ' + version,
  value: id,
})
const additional = computed(() =>
  status.mods
    .filter(
      (m) =>
        !status.profiles.find((p) => p.id === profile.value)?.packages.some((p) => p.id === m.id),
    )
    .map(option),
)
function resetPacks() {
  mods.value = []
  resources.value = []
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
        (p: { namespace: string }) => typeof p?.namespace === 'string' && p.namespace.length <= 128,
      )
    )
      throw new Error()
    const ids = new Set<string>(header.packages.map((p: { namespace: string }) => p.namespace))
    pins.value = [...ids]
    if (!name.value.trim()) name.value = header.preview.name.slice(0, 48)
    const matching = status.profiles
      .filter((p) => p.packages.every((pack) => ids.has(pack.id)))
      .sort((a, b) => b.packages.length - a.packages.length)[0]
    if (matching) profile.value = matching.id
    mods.value = additional.value.filter((m) => ids.has(m.value)).map((m) => m.value)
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
  if (
    duplicate.value ||
    busy.value ||
    !name.value.trim() ||
    !profile.value ||
    status.worlds.length >= 5
  )
    return
  error.value = ''
  const common = {
    name: name.value.trim(),
    profile: profile.value,
    mods: mods.value,
    resources: resources.value,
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
    style="width: min(540px, 94vw); max-height: 92dvh; overflow: auto"
    :mask-closable="false"
    :close-on-esc="!busy"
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
      <NFormItem :label="t('worlds.profile')" required :show-feedback="false">
        <NSelect
          v-model:value="profile"
          :options="profiles"
          :aria-label="t('worlds.profile')"
          @update:value="resetPacks"
        />
      </NFormItem>
      <NFormItem :label="t('worlds.mods')" :show-feedback="false">
        <NSelect
          v-model:value="mods"
          :options="additional"
          multiple
          :disabled="!additional.length || busy"
          :placeholder="t(additional.length ? 'worlds.optional' : 'worlds.none')"
          :aria-label="t('worlds.mods')"
        />
      </NFormItem>
      <NFormItem :label="t('worlds.resources')" :show-feedback="false">
        <NSelect
          v-model:value="resources"
          :options="status.resources.map(option)"
          multiple
          :disabled="!status.resources.length || busy"
          :placeholder="t(status.resources.length ? 'worlds.optional' : 'worlds.none')"
          :aria-label="t('worlds.resources')"
        />
      </NFormItem>
      <p v-if="resources.length > 1" class="detail">{{ t('worlds.order') }}</p>
      <NAlert v-if="error || status.worlds.length >= 5" type="error" role="alert">{{
        t(error || 'errors.worldLimit')
      }}</NAlert>
      <div class="row" style="justify-content: flex-end">
        <NButton :disabled="busy" @click="emit('close')">{{ t('common.cancel') }}</NButton>
        <NButton
          type="primary"
          attr-type="submit"
          :loading="busy"
          :disabled="
            duplicate ||
            !name.trim() ||
            !profile ||
            status.worlds.length >= 5 ||
            (operation === 'import' && !archive)
          "
        >
          {{ t(operation === 'create' ? 'worlds.submitCreate' : 'worlds.submitImport') }}
        </NButton>
      </div>
    </NForm>
  </NModal>
</template>
<style scoped>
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
