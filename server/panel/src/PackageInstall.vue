<script setup lang="ts">
import { onUnmounted, ref } from 'vue'
import { NModal, NInput, NButton, NIcon, NAlert, NForm, NFormItem } from 'naive-ui'
import { DocumentOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { github, local } from '../../../shared/cvpack/source'
import { normalize, metadata } from '../../../shared/cvpack/manifest'
import { usePanel } from './panel'
const { origin } = defineProps<{ origin: 'local' | 'github' }>()
const emit = defineEmits<{ close: [] }>()
const { t } = useI18n()
const { pending, act } = usePanel()
const input = ref('')
const file = ref<File>()
const picker = ref<HTMLInputElement>()
const busy = ref(false)
const error = ref('')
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
  if (busy.value || pending.value || (origin === 'local' && !file.value)) return
  busy.value = true
  error.value = ''
  try {
    // Players receive exactly the URL validated by github(). Remove private
    // query strings and fragments, leaving credentials and bad paths to reject.
    const source = origin === 'github' ? input.value.trim().split(/[?#]/, 1)[0]! : undefined
    const data =
      source !== undefined
        ? await github(source, AbortSignal.any([controller.signal, AbortSignal.timeout(90000)]))
        : await local([file.value!])
    if (!metadata(data)) throw new Error('packageInvalid')
    normalize(data)
    if (!controller.signal.aborted && (await act('install', { files: data, github: source })))
      emit('close')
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
          :disabled="!!pending || (origin === 'local' ? !file : !input.trim())"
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
