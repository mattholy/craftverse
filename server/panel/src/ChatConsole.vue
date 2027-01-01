<script setup lang="ts">
import { nextTick, ref, computed, watch, onMounted } from 'vue'
import { NButton, NInput, NCard, NEmpty, NIcon, NRadioButton, NRadioGroup } from 'naive-ui'
import { SendOutline, TerminalOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Status } from './panel'
import ChatLine from './ChatLine.vue'
const { status } = defineProps<{ status: Status }>()
const { t, te, locale } = useI18n()
const { confirm, pending, act, time } = usePanel()
const scope = ref<'all' | 'messages' | 'log'>('all')
const entries = computed(() =>
  [
    ...(scope.value === 'messages' ? [] : status.console),
    ...(scope.value === 'log' ? [] : status.chat),
  ].sort((a, b) => a.at - b.at),
)
const day = computed(() => new Intl.DateTimeFormat(locale.value))
const date = (stamp: number) => day.value.format(stamp)
const mode = ref<'chat' | 'command'>('chat')
const drafts = ref({ chat: '', command: '' })
const text = computed({
  get: () => drafts.value[mode.value],
  set: (v) => (drafts.value[mode.value] = v),
})
const list = ref<HTMLElement>()
const atEnd = ref(true)
function follow() {
  if (list.value) list.value.scrollTop = list.value.scrollHeight
  atEnd.value = true
}
function onScroll() {
  const node = list.value
  if (node) atEnd.value = node.scrollHeight - node.scrollTop - node.clientHeight <= 48
}
onMounted(follow)
watch(
  () => entries.value.at(-1),
  async () => {
    if (atEnd.value) {
      await nextTick()
      follow()
    }
  },
)
watch(scope, async () => {
  await nextTick()
  follow()
})
async function send() {
  const selected = mode.value
  const value = text.value.trim()
  if (!status.active || !value || pending.value) return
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
    <div class="spread wrap head">
      <NRadioGroup size="small" v-model:value="scope" :aria-label="t('chat.history')">
        <NRadioButton value="all">{{ t('chat.all') }}</NRadioButton>
        <NRadioButton value="messages">{{ t('chat.messages') }}</NRadioButton>
        <NRadioButton value="log">{{ t('chat.log') }}</NRadioButton>
      </NRadioGroup>
      <NButton v-if="!atEnd" type="primary" text @click="follow">{{ t('chat.latest') }}</NButton>
      <span v-else class="detail">{{ t('chat.history') }}</span>
    </div>
    <div class="stream" role="log" :aria-label="t('nav.chat')" ref="list" @scroll="onScroll">
      <NEmpty v-if="!entries.length" :description="t('chat.none')" />
      <template v-for="(item, i) in entries" :key="i">
        <div class="day" v-if="!i || date(item.at) !== date(entries[i - 1]!.at)">
          {{ date(item.at) }}
        </div>
        <div
          v-if="'code' in item"
          class="event"
          :class="{ warning: ['failed', 'saveFailed'].includes(item.code) }"
        >
          <time>{{ time(item.at) }}</time>
          <NIcon :aria-label="t('chat.log')"><TerminalOutline /></NIcon>
          <span>{{
            item.code === 'failed'
              ? t('console.failed', { name: t('errors.' + item.args.name) })
              : te('console.' + item.code)
                ? t('console.' + item.code, item.args)
                : t('audit.other')
          }}</span>
        </div>
        <ChatLine v-else :item="item" />
      </template>
    </div>
    <p v-if="!status.active" style="margin-top: 12px">{{ t('chat.waiting') }}</p>
    <form v-else @submit.prevent="send">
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
.head {
  margin-bottom: 12px;
}
.day {
  font-size: 12px;
  color: #60746c;
  display: flex;
  align-items: center;
  gap: 12px;
  margin: 12px 0;
}
.day::after {
  content: '';
  background: #e6ece9;
  flex: 1;
  height: 1px;
}
.event {
  display: flex;
  align-items: baseline;
  gap: 10px;
  padding: 6px 0;
  font-family: ui-monospace, Menlo, monospace;
  font-size: 13px;
  color: #385d51;
  overflow-wrap: anywhere;
}
.event time,
.event .n-icon {
  flex: none;
}
.event.warning {
  color: #a05e16;
}
.stream {
  height: clamp(220px, calc(100dvh - 465px), 720px);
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
