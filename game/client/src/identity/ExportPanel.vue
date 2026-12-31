<script setup lang="ts">
import { ref, onBeforeUnmount } from 'vue'
import { t, type Message } from '../i18n'
import { appearance, exportIdentity, type Identity } from './vault'
import { download } from './file'
import ProfileCard from './ProfileCard.vue'
const props = defineProps<{ id: Identity }>()
const emit = defineEmits<{ close: [] }>()
const password = ref('')
const passphrase = ref('')
const repeat = ref('')
const busy = defineModel<boolean>('busy', { required: true })
const error = ref<Message['key']>()
let disposed = false
onBeforeUnmount(() => {
  disposed = true
})
async function submit() {
  if (busy.value) return
  if (passphrase.value.length < 10 || passphrase.value !== repeat.value) {
    error.value = 'identity.mismatch'
    return
  }
  busy.value = true
  error.value = undefined
  try {
    const data = await exportIdentity(props.id, password.value, passphrase.value)
    if (!disposed) {
      download(props.id.fingerprint + '.cvidentity', data)
      emit('close')
    }
  } catch {
    error.value = 'identity.exportError'
  } finally {
    password.value = passphrase.value = repeat.value = ''
    busy.value = false
  }
}
</script>
<template>
  <form id="export-character" @submit.prevent="submit">
    <ProfileCard :id="id" />
    <fieldset :disabled="busy">
      <div class="character-actions">
        <button
          type="button"
          v-if="id.gpg"
          @click="download(id.gpg.fingerprint + '.asc', id.gpg.publicKey)"
        >
          {{ t('identity.gpgExport') }}
        </button>
        <button type="button" @click="download('appearance.json', appearance(id))">
          {{ t('identity.share') }}
        </button>
      </div>
      <p v-if="!id.gpg">{{ t('identity.upgrade') }}</p>
      <template v-else>
        <p>{{ t('identity.risk') }}</p>
        <label
          >{{ t('identity.local')
          }}<input type="password" autocomplete="off" v-model="password" maxlength="256"
        /></label>
        <label
          >{{ t('identity.passphrase')
          }}<input type="password" autocomplete="new-password" v-model="passphrase" maxlength="256"
        /></label>
        <label
          >{{ t('identity.repeat')
          }}<input type="password" autocomplete="new-password" v-model="repeat" maxlength="256"
        /></label>
        <p v-if="error" role="alert">{{ t(error) }}</p>
      </template>
    </fieldset>
  </form>
</template>
