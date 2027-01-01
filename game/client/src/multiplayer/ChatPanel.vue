<script setup lang="ts">
import { ref } from 'vue'
import { t } from '../i18n'
import { validChat, type Chat } from './chat'
const { chat } = defineProps<{ chat: Chat }>()
const draft = ref('')
function post() {
  if (!validChat(draft.value)) return
  chat.send?.(draft.value.trim())
  draft.value = ''
}
</script>
<template>
  <div class="chat" @keydown.stop>
    <div class="log" aria-live="polite">
      <p v-for="(line, i) in chat.lines.value" :key="i">
        <strong v-if="line.system === true">{{ t('online.notice', { text: line.text }) }}</strong>
        <template v-else>{{
          t('online.line', { name: line.name, id: line.id, text: line.text })
        }}</template>
      </p>
    </div>
    <div class="send">
      <input
        v-model="draft"
        :aria-label="t('online.chat')"
        :placeholder="t('online.chat')"
        maxlength="160"
        autocomplete="off"
        @keydown.enter.prevent="post"
      />
      <button type="button" :disabled="!validChat(draft)" @click="post">
        {{ t('online.send') }}
      </button>
    </div>
  </div>
</template>
<style scoped>
.chat {
  width: 100%;
  min-width: 0;
}
.log {
  max-height: 8em;
  overflow: auto;
  text-align: left;
  overflow-wrap: anywhere;
}
.log p {
  margin: 2px 0;
  color: #c6edf9;
}
.send {
  display: flex;
  gap: 6px;
}
.send input {
  flex: 1;
  min-width: 0;
  padding: 6px;
}
</style>
