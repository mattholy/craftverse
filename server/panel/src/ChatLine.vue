<script setup lang="ts">
import { NAvatar, NIcon } from 'naive-ui'
import { MegaphoneOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Line } from './panel'
const { item } = defineProps<{ item: Line }>()
const { t } = useI18n()
const { time } = usePanel()
</script>
<template>
  <div class="line" :class="{ notice: item.system }">
    <NAvatar
      :size="32"
      :color="item.system ? '#e6f3ea' : '#f0f3f2'"
      style="color: #266953; flex: none"
    >
      <NIcon v-if="item.system"><MegaphoneOutline /></NIcon>
      <template v-else>{{ [...item.name][0] }}</template>
    </NAvatar>
    <div class="line-body">
      <div class="spread">
        <strong>{{ item.system ? t('chat.server') : item.name }}</strong
        ><time>{{ time(item.at) }}</time>
      </div>
      <div>{{ item.text }}</div>
    </div>
  </div>
</template>
<style scoped>
.line {
  display: flex;
  align-items: flex-start;
  gap: 12px;
  padding: 10px 0;
}
.line-body {
  min-width: 0;
  flex: 1;
  overflow-wrap: anywhere;
}
.notice strong {
  color: #167153;
}
</style>
