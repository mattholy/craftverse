<script setup lang="ts">
import { t } from '../i18n'
import type { Identity } from './vault'
import Portrait from './Portrait.vue'
defineProps<{ id: Identity }>()
</script>
<template>
  <div class="card">
    <Portrait :data="id.profile.avatar" :label="t('identity.avatar')" />
    <Portrait :data="id.profile.skin" :label="t('identity.skin')" />
    <div>
      <strong>{{ id.profile.name }}</strong
      ><small>{{ id.fingerprint }}</small
      ><small>{{ t(`identity.${id.profile.model}`) }}</small>
      <small v-if="id.gpg">{{ t('identity.gpg', { fingerprint: id.gpg.fingerprint }) }}</small>
    </div>
  </div>
</template>
<style scoped>
.card {
  display: flex;
  align-items: center;
  gap: 10px;
  overflow-wrap: anywhere;
  margin: 14px 0;
}
.card small {
  font-family: monospace;
}
</style>
