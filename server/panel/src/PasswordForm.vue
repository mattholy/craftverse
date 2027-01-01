<script setup lang="ts">
import { ref, computed } from 'vue'
import { NButton, NForm, NFormItem, NInput, NIcon, NAlert, useMessage } from 'naive-ui'
import { LockClosedOutline, ArrowForwardOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel } from './panel'
const { t } = useI18n()
const { pending, state, issue, authenticate } = usePanel()
const current = ref('')
const password = ref('')
const repeat = ref('')
const invalid = ref('')
const message = useMessage()
const isLogin = computed(() => state.value === 'guest')
async function submit() {
  invalid.value = ''
  issue.value = ''
  if (!isLogin.value) {
    if ([...password.value].length < 12 || [...password.value].length > 128) {
      invalid.value = 'errors.weak'
      return
    }
    if (password.value !== repeat.value) {
      invalid.value = 'errors.match'
      return
    }
  }
  if (
    await authenticate(
      isLogin.value ? 'login' : 'password',
      isLogin.value
        ? { password: current.value }
        : { current: current.value, password: password.value },
    )
  ) {
    if (password.value) message.success(t('auth.changed'))
    current.value = password.value = repeat.value = ''
  }
}
</script>
<template>
  <NForm label-placement="top" :disabled="!!pending" @submit.prevent="submit">
    <NFormItem
      v-if="state !== 'change'"
      :label="t(isLogin ? 'auth.password' : 'auth.current')"
      :show-feedback="false"
    >
      <NInput
        v-model:value="current"
        type="password"
        size="large"
        show-password-on="click"
        :placeholder="t('auth.passwordHint')"
        :input-props="{
          autocomplete: 'current-password',
          required: true,
          'aria-label': t(isLogin ? 'auth.password' : 'auth.current'),
        }"
      >
        <template #prefix
          ><NIcon><LockClosedOutline /></NIcon
        ></template>
      </NInput>
    </NFormItem>
    <template v-if="!isLogin">
      <NFormItem :label="t('auth.new')" :show-feedback="false">
        <NInput
          v-model:value="password"
          type="password"
          size="large"
          show-password-on="click"
          :placeholder="t('auth.hint')"
          :input-props="{
            autocomplete: 'new-password',
            required: true,
            'aria-label': t('auth.new'),
          }"
        />
      </NFormItem>
      <NFormItem :label="t('auth.repeat')" :show-feedback="false">
        <NInput
          v-model:value="repeat"
          type="password"
          size="large"
          show-password-on="click"
          :placeholder="t('auth.repeatHint')"
          :input-props="{
            autocomplete: 'new-password',
            required: true,
            'aria-label': t('auth.repeat'),
          }"
        />
      </NFormItem>
    </template>
    <NAlert type="error" v-if="invalid || issue" role="alert">{{ t(invalid || issue) }}</NAlert>
    <NButton type="primary" attr-type="submit" size="large" block :loading="!!pending">
      {{ t(isLogin ? 'auth.login' : state === 'change' ? 'auth.create' : 'auth.update') }}
      <NIcon style="margin-left: 8px"><ArrowForwardOutline /></NIcon>
    </NButton>
  </NForm>
</template>
<style scoped>
.n-form {
  display: grid;
  gap: 18px;
}
</style>
