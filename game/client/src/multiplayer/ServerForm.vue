<script setup lang="ts">
import { onUnmounted, ref, shallowRef } from 'vue'
import { msg, t, type Message } from '../i18n'
import { connect } from './transport'

const address = ref('')
const status = shallowRef<Message>()
const pending = shallowRef<AbortController>()
async function check() {
  if (pending.value) return
  const controller = new AbortController()
  pending.value = controller
  status.value = msg('online.checking')
  try {
    await connect(address.value.trim(), controller.signal)
    status.value = msg('online.ok')
  } catch (error) {
    status.value = msg(
      error instanceof Error && error.message === 'cv:serverAddress'
        ? 'errors.serverAddress'
        : 'errors.transport',
    )
  } finally {
    pending.value = undefined
  }
}
onUnmounted(() => pending.value?.abort())
</script>

<template>
  <form class="server" @submit.prevent="check">
    <label
      >{{ t('online.address') }}
      <input
        v-model="address"
        :disabled="!!pending"
        autocomplete="off"
        spellcheck="false"
        maxlength="110"
        @input="status = undefined"
      />
    </label>
    <button :disabled="!!pending || !address.trim()">{{ t('online.check') }}</button>
    <p role="status">{{ t(status ?? msg('online.hint')) }}</p>
  </form>
</template>

<style scoped>
.server {
  display: grid;
  gap: 12px;
  text-align: center;
}
label {
  display: grid;
  gap: 8px;
}
input {
  min-width: 0;
  padding: 8px;
}
button {
  justify-self: center;
  padding-inline: 2em;
}
p {
  margin: 0;
}
</style>
