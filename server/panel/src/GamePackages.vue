<script setup lang="ts">
import { NButton, NCard, NTag, NSwitch, NEmpty, NTabs, NTabPane, NIcon } from 'naive-ui'
import { CopyOutline, CubeOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { type Status, usePanel } from './panel'
const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { pending, copy, act, confirm } = usePanel()
function activate(id: string) {
  confirm(t('packages.activate'), t('packages.change', { id }), () => act('profile', { id }))
}
</script>
<template>
  <NCard>
    <NTabs type="line" animated>
      <NTabPane name="profiles" :tab="t('packages.mods')">
        <p>{{ t('packages.explain') }}</p>
        <section v-for="profile in status.profiles" :key="profile.id">
          <div class="spread wrap">
            <strong class="row"
              ><NIcon><CubeOutline /></NIcon>{{ profile.id }}</strong
            >
            <NTag type="success" v-if="profile.active" :bordered="false">{{
              t('packages.active')
            }}</NTag>
            <NButton v-else size="small" :disabled="!!pending" @click="activate(profile.id)">{{
              t('packages.activate')
            }}</NButton>
          </div>
          <div v-for="pack in profile.packages" :key="pack.digest" class="pack">
            <span>{{ pack.id }}</span
            ><NTag size="small" :bordered="false">{{ pack.version }}</NTag>
            <code :title="pack.digest">{{ pack.digest }}</code>
            <NButton text :aria-label="t('packages.digest')" @click="copy(pack.digest)"
              ><NIcon><CopyOutline /></NIcon
            ></NButton>
          </div>
        </section>
      </NTabPane>
      <NTabPane name="resources" :tab="t('packages.resources')">
        <p>{{ t('packages.detail') }}</p>
        <NEmpty v-if="!status.resources.length" :description="t('packages.empty')" />
        <section v-for="r in status.resources" :key="r.id" class="spread">
          <div class="row wrap">
            <strong>{{ r.id }}</strong
            ><NTag size="small" :bordered="false">{{ r.version }}</NTag>
          </div>
          <NSwitch
            :value="r.enabled"
            :disabled="!!pending"
            :aria-label="t('packages.toggle', { id: r.id })"
            @update:value="(enabled) => act('resource', { id: r.id, enabled })"
          />
        </section>
      </NTabPane>
    </NTabs>
  </NCard>
</template>
<style scoped>
section {
  border-top: 1px solid #e6ece9;
  margin-top: 20px;
  padding-top: 20px;
  overflow-wrap: anywhere;
}
strong {
  font-size: 16px;
}
.pack {
  display: grid;
  grid-template-columns: minmax(70px, 1fr) auto minmax(0, 1.8fr) auto;
  align-items: center;
  gap: 16px;
  margin: 12px 0;
}
code {
  white-space: nowrap;
  text-overflow: ellipsis;
  overflow: hidden;
}
.n-empty {
  padding: 40px 0;
}
</style>
