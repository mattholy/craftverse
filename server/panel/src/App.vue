<script setup lang="ts">
import { computed, watchEffect } from 'vue'
import { useI18n } from 'vue-i18n'
import {
  NConfigProvider,
  NDialogProvider,
  NMessageProvider,
  enUS,
  zhCN,
  dateEnUS,
  dateZhCN,
  type GlobalThemeOverrides,
} from 'naive-ui'
import ServerPanel from './ServerPanel.vue'

const { locale, t } = useI18n()
const chinese = computed(() => locale.value === 'zh-CN')
watchEffect(() => {
  document.documentElement.lang = locale.value
  document.title = t('brand.title')
})
const theme: GlobalThemeOverrides = {
  common: {
    primaryColor: '#167153',
    primaryColorHover: '#208764',
    primaryColorPressed: '#11553f',
    primaryColorSuppl: '#208764',
    successColor: '#167153',
    warningColor: '#a05e16',
    warningColorHover: '#b87427',
    warningColorPressed: '#844605',
    placeholderColor: '#778780',
    textColor1: '#182d28',
    textColor2: '#344b45',
    textColor3: '#667c75',
    borderColor: '#dce6e0',
    dividerColor: '#e6ece9',
    borderRadius: '8px',
    borderRadiusSmall: '6px',
    bodyColor: '#f6f8f7',
    fontFamily:
      'Inter, system-ui, -apple-system, BlinkMacSystemFont, "PingFang SC", "Microsoft YaHei", sans-serif',
    fontWeightStrong: '650',
    heightMedium: '38px',
    heightLarge: '44px',
  },
  Card: { borderRadius: '14px', titleFontSizeMedium: '16px', paddingMedium: '20px 22px' },
  Button: { fontWeight: '550', fontWeightStrong: '650' },
  Menu: { itemColorActive: '#e6f3ed', itemColorActiveHover: '#e6f3ed', itemHeight: '44px' },
}
</script>
<template>
  <NConfigProvider
    :theme-overrides="theme"
    :locale="chinese ? zhCN : enUS"
    :date-locale="chinese ? dateZhCN : dateEnUS"
  >
    <NMessageProvider :max="3"
      ><NDialogProvider><ServerPanel /></NDialogProvider
    ></NMessageProvider>
  </NConfigProvider>
</template>
