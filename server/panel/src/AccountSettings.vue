<script setup lang="ts">
import { ref } from 'vue'
import { NButton, NCard, NIcon, NAlert, NTag, NModal } from 'naive-ui'
import { CopyOutline, KeyOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { type Status, usePanel } from './panel'
import PasswordForm from './PasswordForm.vue'
const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { act, pending, confirm, copy } = usePanel()
const secret = ref('')
const endpoint = new URL('./mcp', location.href).href
function token(enabled: boolean) {
  async function run() {
    const result = await act('token', { enabled })
    secret.value = result?.token ?? ''
  }
  if (status.token)
    confirm(t(enabled ? 'security.rotate' : 'security.revoke'), t('security.warning'), run, true)
  else void run()
}
</script>
<template>
  <div class="accounts">
    <NCard :title="t('security.mcpTitle')">
      <template #header-extra
        ><NTag :bordered="false" :type="status.token ? 'success' : 'default'">{{
          t(status.token ? 'security.enabled' : 'security.inactive')
        }}</NTag></template
      >
      <p>{{ t('security.help') }}</p>
      <div class="endpoint">
        <code>{{ endpoint }}</code>
        <NButton quaternary circle @click="copy(endpoint)" :aria-label="t('security.copyEndpoint')"
          ><template #icon
            ><NIcon><CopyOutline /></NIcon></template
        ></NButton>
      </div>
      <NAlert type="warning">{{ t('security.trust') }}</NAlert>
      <div class="row wrap" style="margin-top: 18px">
        <NButton type="primary" :disabled="!!pending" @click="token(true)">
          <template #icon
            ><NIcon><KeyOutline /></NIcon></template
          >{{ t(status.token ? 'security.rotate' : 'security.enable') }}
        </NButton>
        <NButton
          v-if="status.token"
          type="error"
          ghost
          :disabled="!!pending"
          @click="token(false)"
          >{{ t('security.revoke') }}</NButton
        >
      </div>
    </NCard>
    <NCard :title="t('auth.update')">
      <PasswordForm />
    </NCard>
  </div>
  <NModal
    :show="!!secret"
    :mask-closable="false"
    :close-on-esc="false"
    :closable="false"
    preset="card"
    style="width: min(460px, 92vw)"
    :title="t('security.token')"
    @update:show="secret = ''"
  >
    <p>{{ t('security.once') }}</p>
    <div class="endpoint">
      <code>{{ secret }}</code>
    </div>
    <div class="row wrap" style="justify-content: flex-end">
      <NButton @click="copy(secret)">{{ t('security.copyToken') }}</NButton>
      <NButton type="primary" @click="secret = ''">{{ t('security.done') }}</NButton>
    </div>
  </NModal>
</template>
<style scoped>
.accounts {
  display: grid;
  grid-template-columns: 1.15fr 1fr;
  gap: 18px;
  align-items: start;
}
.endpoint {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
  padding: 10px 14px;
  background: #f3f7f5;
  border-radius: 8px;
  margin: 12px 0;
  overflow-wrap: anywhere;
}
.endpoint code {
  color: #173b2e;
  font-size: 14px;
}
@media (max-width: 1020px) {
  .accounts {
    grid-template-columns: minmax(0, 1fr);
  }
}
</style>
