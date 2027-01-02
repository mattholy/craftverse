<script setup lang="ts">
import { onUnmounted, ref, watch } from 'vue'
import { NModal, NInput, NSelect, NButton, NIcon, NAlert, NForm, NFormItem } from 'naive-ui'
import { DocumentOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { useGithubVersions } from '../../../shared/cvpack/useGithubVersions'
import { local } from '../../../shared/cvpack/source'
import { normalize, metadata } from '../../../shared/cvpack/manifest'
import { errorKey, usePanel } from './panel'
const { origin } = defineProps<{ origin: 'local' | 'github' }>()
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const { pending, act, githubPackage, githubVersions } = usePanel()
const input = ref('')
const file = ref<File>()
const picker = ref<HTMLInputElement>()
const busy = ref(false)
const error = ref('')
const {
  versions,
  selected: release,
  loading,
  failure,
  pinned,
  refresh,
} = useGithubVersions(() => input.value, githubVersions)
watch([input, release], () => {
  error.value = ''
})
const controller = new AbortController()
onUnmounted(() => controller.abort())
function choose(event: Event) {
  const field = event.target as HTMLInputElement
  const selected = field.files?.[0]
  if (!selected) return
  field.value = ''
  file.value = selected.name.endsWith('.cvpack') ? selected : undefined
  error.value = file.value ? '' : 'errors.packageInvalid'
}
async function install() {
  if (busy.value || pending.value || (origin === 'local' ? !file.value : !pinned.value)) return
  busy.value = true
  error.value = ''
  try {
    // Never send private query strings or fragments to the server or players.
    const source = origin === 'github' ? pinned.value : undefined
    const data =
      source !== undefined
        ? await githubPackage(source, controller.signal)
        : await local([file.value!])
    if (!metadata(data)) throw new Error('packageInvalid')
    if (data['ui/panels.json']) throw new Error('packageUI')
    normalize(data)
    if (!controller.signal.aborted && (await act('install', { files: data, github: source })))
      emit('close')
  } catch (e) {
    const key = errorKey(e)
    error.value =
      key !== 'errors.failed' ? key : origin === 'local' ? 'errors.packageInvalid' : 'errors.github'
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
      <template v-if="origin === 'github'">
        <NFormItem :label="t('packages.url')" :show-feedback="false">
          <NInput
            v-model:value="input"
            :disabled="busy"
            :input-props="{ 'aria-label': t('packages.url'), required: true }"
            :placeholder="t('packages.hint')"
          />
        </NFormItem>
        <span v-if="loading" role="status">{{ t('packages.loadingVersions') }}</span>
        <template v-else-if="failure">
          <NAlert type="error" role="alert">{{
            t(errorKey(failure) === 'errors.failed' ? 'errors.github' : errorKey(failure))
          }}</NAlert>
          <NButton @click="refresh">{{ t('packages.retryVersions') }}</NButton>
        </template>
        <NFormItem
          v-else-if="versions.length"
          :label="t('packages.releaseVersion')"
          :show-feedback="false"
        >
          <NSelect
            v-model:value="release"
            :aria-label="t('packages.releaseVersion')"
            :disabled="busy"
            :options="versions.map((value) => ({ label: 'v' + value, value }))"
          />
        </NFormItem>
      </template>
      <template v-else>
        <p>{{ t('packages.fileHint') }}</p>
        <input
          type="file"
          accept=".cvpack"
          ref="picker"
          hidden
          :aria-label="t('packages.file')"
          @change="choose"
        />
        <div class="row wrap">
          <NButton @click="picker?.click()" :disabled="busy"
            ><template #icon
              ><NIcon><DocumentOutline /></NIcon></template
            >{{ t('packages.file') }}</NButton
          >
          <strong v-if="file">{{ file.name }}</strong>
        </div>
      </template>
      <NAlert type="warning">{{
        t(origin === 'github' ? 'packages.githubNotice' : 'packages.localNotice')
      }}</NAlert>
      <NAlert v-if="error" type="error" role="alert">{{ t(error) }}</NAlert>
      <div class="row" style="justify-content: flex-end">
        <NButton :disabled="!!pending" @click="emit('close')">{{ t('common.cancel') }}</NButton>
        <NButton
          type="primary"
          attr-type="submit"
          :loading="busy"
          :disabled="!!pending || (origin === 'local' ? !file : !pinned)"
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
