<script setup lang="ts">
import { NButton, NIcon, NDropdown } from 'naive-ui'
import { LanguageOutline, ChevronDownOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
const { t, locale } = useI18n()
function change(value: string) {
  locale.value = value
  try {
    localStorage.setItem('craftverse.panel.locale', value)
  } catch {
    /* Session only. */
  }
}
</script>
<template>
  <NDropdown
    trigger="click"
    :options="[
      { label: t('common.zh'), key: 'zh-CN' },
      { label: t('common.en'), key: 'en-US' },
    ]"
    @select="change"
  >
    <NButton quaternary :aria-label="t('common.language')">
      <template #icon
        ><NIcon><LanguageOutline /></NIcon
      ></template>
      {{ t(locale === 'zh-CN' ? 'common.zh' : 'common.en') }}
      <NIcon style="margin-left: 6px" size="14"><ChevronDownOutline /></NIcon>
    </NButton>
  </NDropdown>
</template>
