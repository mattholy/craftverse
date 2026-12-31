<script setup lang="ts">
import FileField from '../FileField.vue'
import { ref, shallowRef } from 'vue'
import { t, type Message } from '../i18n'
import { preview, loadIdentities, type Identity } from './vault'
import ProfileCard from './ProfileCard.vue'
defineEmits<{ close: []; accept: [incoming: Identity, previous?: Identity] }>()
const bundle = shallowRef<File>()
const incoming = shallowRef<Identity>()
const previous = shallowRef<Identity>()
const passphrase = ref('')
const password = ref('')
const confirm = ref('')
const error = ref<Message['key']>()
const busy = ref(false)
async function inspect() {
  if (busy.value || !bundle.value) return
  if (password.value.length < 10 || password.value !== confirm.value) {
    error.value = 'identity.mismatch'
    return
  }
  busy.value = true
  error.value = undefined
  try {
    const id = await preview(bundle.value, passphrase.value, password.value)
    const { list } = await loadIdentities()
    previous.value = list.find((other) => other.publicKey === id.publicKey)
    incoming.value = id
  } catch {
    error.value = 'identity.badFile'
  } finally {
    busy.value = false
    passphrase.value = password.value = confirm.value = ''
  }
}
</script>
<template>
  <template v-if="incoming">
    <h3>{{ t('identity.incoming', { revision: incoming.profile.revision }) }}</h3>
    <ProfileCard :id="incoming" />
    <template v-if="previous">
      <h3>{{ t('identity.conflict', { revision: previous.profile.revision }) }}</h3>
      <ProfileCard :id="previous" />
      <p>{{ t('identity.replace') }}</p>
      <div class="actions">
        <button @click="$emit('close')">{{ t('identity.keep') }}</button>
        <button class="quiet" @click="$emit('accept', incoming, previous)">
          {{ t('identity.restore') }}
        </button>
      </div>
    </template>
    <button v-else @click="$emit('accept', incoming)">{{ t('identity.add') }}</button>
  </template>
  <form v-else @submit.prevent="inspect">
    <fieldset :disabled="busy">
      <p>{{ t('identity.trust') }}</p>
      <label
        >{{ t('identity.file')
        }}<FileField
          accept=".cvidentity"
          @change="bundle = ($event.target as HTMLInputElement).files?.[0]"
      /></label>
      <label
        >{{ t('identity.passphrase')
        }}<input type="password" autocomplete="off" v-model="passphrase" maxlength="256"
      /></label>
      <label
        >{{ t('identity.fresh')
        }}<input type="password" autocomplete="new-password" v-model="password" maxlength="256"
      /></label>
      <label
        >{{ t('identity.repeat')
        }}<input type="password" autocomplete="new-password" v-model="confirm" maxlength="256"
      /></label>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <button :disabled="!bundle">{{ t('identity.preview') }}</button>
    </fieldset>
  </form>
</template>
