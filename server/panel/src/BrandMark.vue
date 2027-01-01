<script setup lang="ts">
import { useI18n } from 'vue-i18n'
const { t } = useI18n()
</script>
<template>
  <div class="brand">
    <svg width="38" height="42" viewBox="0 0 40 44" fill="none" aria-hidden="true">
      <path d="M20 1 39 11 20 21 1 11Z" fill="#82c897" />
      <path d="M1 11 20 21V43L1 33Z" fill="#228263" />
      <path d="M39 11 20 21V43L39 33V25L28 31V25L39 19Z" fill="#114936" />
      <path d="M1 11 20 21V29L1 19Z" fill="#52ad79" />
      <path d="M10 6 20 11 30 6 20 1Z" fill="#c2e997" />
    </svg>
    <div>
      <b>{{ t('brand.name') }}</b
      ><span>{{ t('brand.console') }}</span>
    </div>
  </div>
</template>
