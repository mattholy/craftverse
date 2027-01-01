<script setup lang="ts">
import { nextTick, ref, computed, watch, onMounted } from 'vue'
import { NButton, NInput, NCard, NEmpty, NIcon, NRadioButton, NRadioGroup } from 'naive-ui'
import { SendOutline, TerminalOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Status } from './panel'
import ChatLine from './ChatLine.vue'
const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { confirm, pending, act } = usePanel()
const mode = ref<'chat' | 'command'>('chat')
const drafts = ref({ chat: '', command: '' })
const text = computed({
  get: () => drafts.value[mode.value],
  set: (v) => (drafts.value[mode.value] = v),
})
const list = ref<HTMLElement>()
onMounted(() => {
  if (list.value) list.value.scrollTop = list.value.scrollHeight
})
watch(
  () => status.chat.at(-1)?.at,
  async () => {
    const node = list.value
    if (node && node.scrollHeight - node.scrollTop - node.clientHeight <= 48) {
      await nextTick()
      node.scrollTop = node.scrollHeight
    }
  },
)
async function send() {
  const selected = mode.value
  const value = text.value.trim()
  if (!value || pending.value) return
  const execute = async () => {
    if ((await act(selected, { text: value })) && drafts.value[selected].trim() === value)
      drafts.value[selected] = ''
  }
  if (selected === 'command' && !/^\/(?:list|save|say)(?:\s|$)/.test(value))
    confirm(t('chat.run'), value, execute, true)
  else await execute()
}
</script>
<template>
  <NCard>
    <div class="stream" role="log" :aria-label="t('nav.chat')" ref="list">
      <NEmpty v-if="!status.chat.length" :description="t('chat.empty')" />
      <ChatLine v-for="(item, i) in status.chat" :key="i" :item="item" />
    </div>
    <form @submit.prevent="send">
      <NRadioGroup v-model:value="mode" size="small">
        <NRadioButton value="chat">{{ t('chat.broadcast') }}</NRadioButton>
        <NRadioButton value="command">{{ t('chat.command') }}</NRadioButton>
      </NRadioGroup>
      <p v-if="mode === 'command'">{{ t('chat.guide') }}</p>
      <div class="row">
        <NInput
          v-model:value="text"
          :placeholder="t(mode === 'command' ? 'chat.commandHint' : 'chat.messageHint')"
          :input-props="{ 'aria-label': t(mode === 'command' ? 'chat.command' : 'chat.broadcast') }"
          :maxlength="mode === 'chat' ? 160 : 256"
          show-count
        />
        <NButton type="primary" :loading="!!pending" :disabled="!text.trim()" attr-type="submit">
          <template #icon
            ><NIcon><TerminalOutline v-if="mode === 'command'" /><SendOutline v-else /></NIcon
          ></template>
          {{ t(mode === 'command' ? 'chat.run' : 'chat.send') }}
        </NButton>
      </div>
    </form>
  </NCard>
</template>
<style scoped>
.stream {
  height: clamp(220px, calc(100dvh - 425px), 720px);
  overflow: auto;
  overscroll-behavior: contain;
  padding-right: 8px;
  scrollbar-width: thin;
}
.n-empty {
  padding-top: 10vh;
}
form {
  border-top: 1px solid #e6ece9;
  padding-top: 16px;
  margin-top: 12px;
  display: grid;
  gap: 12px;
}
</style>
