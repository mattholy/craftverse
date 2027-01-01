<script setup lang="ts">
import { NIcon } from 'naive-ui'
import { LockClosedOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'

const { t } = useI18n()
</script>
<template>
  <li class="row base" data-testid="pack-default">
    <NIcon size="16"><LockClosedOutline /></NIcon>
    <span>{{ t('packages.base') }}</span>
    <span class="detail">{{ t('packages.fixed') }}</span>
  </li>
</template>
<style scoped>
.base {
  color: #425e53;
  padding: 11px 10px;
  background: #f4f7f6;
  border-radius: 7px;
}
.detail {
  margin-left: auto;
}
</style>
