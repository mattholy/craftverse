<script setup lang="ts">
import { onUnmounted, ref } from 'vue'
import { NModal, NInput, NButton, NIcon, NAlert, NForm, NFormItem } from 'naive-ui'
import { DocumentOutline, FolderOpenOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { github, local } from './packages'
import { usePanel } from './panel'
const { origin } = defineProps<{ origin: 'local' | 'github' }>()
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const { pending, act } = usePanel()
const input = ref('')
const files = ref<File[]>([])
const json = ref<HTMLInputElement>()
const folder = ref<HTMLInputElement>()
const busy = ref(false)
const error = ref('')
const controller = new AbortController()
onUnmounted(() => controller.abort())
function choose(event: Event) {
  const field = event.target as HTMLInputElement
  files.value = Array.from(field.files ?? [])
  error.value = ''
  field.value = ''
}
async function install() {
  if (busy.value || pending.value) return
  busy.value = true
  error.value = ''
  try {
    const data =
      origin === 'local'
        ? await local(files.value)
        : await github(
            input.value.trim(),
            AbortSignal.any([controller.signal, AbortSignal.timeout(90000)]),
          )
    if (!controller.signal.aborted && (await act('install', { files: data }))) emit('close')
  } catch (e) {
    error.value =
      e instanceof Error && ['packageSize', 'packageInvalid'].includes(e.message)
        ? 'errors.' + e.message
        : origin === 'local'
          ? 'errors.packageInvalid'
          : 'errors.github'
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <NModal
    :show="true"
    preset="card"
    :title="t('packages.' + origin)"
    style="width: min(502px, 94vw); max-height: 92dvh; overflow: auto"
    :mask-closable="false"
    :closable="!pending"
    :close-on-esc="!pending"
    @update:show="emit('close')"
  >
    <NForm label-placement="top" @submit.prevent="install">
      <NFormItem v-if="origin === 'github'" :label="t('packages.url')" :show-feedback="false">
        <NInput
          v-model:value="input"
          :disabled="busy"
          :input-props="{ 'aria-label': t('packages.url'), required: true }"
          :placeholder="t('packages.hint')"
        />
      </NFormItem>
      <template v-else>
        <p>{{ t('packages.fileHint') }}</p>
        <input
          type="file"
          accept=".json"
          ref="json"
          hidden
          :aria-label="t('packages.file')"
          @change="choose"
        />
        <input
          type="file"
          webkitdirectory
          ref="folder"
          hidden
          :aria-label="t('packages.directory')"
          @change="choose"
        />
        <div class="row wrap">
          <NButton @click="json?.click()" :disabled="busy"
            ><template #icon
              ><NIcon><DocumentOutline /></NIcon></template
            >{{ t('packages.file') }}</NButton
          >
          <NButton @click="folder?.click()" :disabled="busy"
            ><template #icon
              ><NIcon><FolderOpenOutline /></NIcon></template
            >{{ t('packages.directory') }}</NButton
          >
        </div>
        <strong v-if="files.length">{{
          files.length === 1 ? files[0]?.name : t('packages.files', { count: files.length })
        }}</strong>
      </template>
      <NAlert type="warning">{{ t('packages.trust') }}</NAlert>
      <NAlert v-if="error" type="error" role="alert">{{ t(error) }}</NAlert>
      <div class="row" style="justify-content: flex-end">
        <NButton :disabled="!!pending" @click="emit('close')">{{ t('common.cancel') }}</NButton>
        <NButton
          type="primary"
          attr-type="submit"
          :loading="busy"
          :disabled="!!pending || (origin === 'local' ? !files.length : !input.trim())"
          >{{ t('packages.install') }}</NButton
        >
      </div>
    </NForm>
  </NModal>
</template>
<style scoped>
.n-form {
  display: grid;
  grid-template-columns: minmax(0, 1fr);
  gap: 16px;
  overflow-wrap: anywhere;
}
</style>
