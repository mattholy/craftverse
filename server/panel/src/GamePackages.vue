<script setup lang="ts">
import { ref } from 'vue'
import PackageInstall from './PackageInstall.vue'
import { NButton, NCard, NTag, NSwitch, NEmpty, NTabs, NTabPane, NIcon } from 'naive-ui'
import { CopyOutline, CubeOutline, CloudUploadOutline, LogoGithub } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { type Status, usePanel } from './panel'
const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { pending, copy, act, active } = usePanel()
const installer = ref<'local' | 'github'>()
</script>
<template>
  <NCard>
    <div class="spread wrap">
      <p>{{ t('packages.manage') }}</p>
      <div class="row wrap">
        <NButton :disabled="!!pending" @click="installer = 'github'">
          <template #icon
            ><NIcon><LogoGithub /></NIcon></template
          >{{ t('packages.github') }}
        </NButton>
        <NButton type="primary" :disabled="!!pending" @click="installer = 'local'">
          <template #icon
            ><NIcon><CloudUploadOutline /></NIcon></template
          >{{ t('packages.local') }}
        </NButton>
      </div>
    </div>
  </NCard>
  <PackageInstall v-if="installer" :origin="installer" @close="installer = undefined" />
  <NCard>
    <NTabs type="line" animated>
      <NTabPane name="profiles" :tab="t('packages.profiles')">
        <p>{{ t('packages.explain') }}</p>
        <section v-for="profile in status.profiles" :key="profile.id">
          <div class="spread wrap">
            <strong class="row"
              ><NIcon><CubeOutline /></NIcon>{{ profile.id }}</strong
            >
            <NTag type="success" v-if="profile.active" :bordered="false">{{
              t('packages.active')
            }}</NTag>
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
      <NTabPane name="mods" :tab="t('packages.mods')">
        <p>{{ t('packages.installed') }}</p>
        <NEmpty v-if="!status.mods.length" :description="t('packages.noMods')" />
        <section v-for="mod in status.mods" :key="mod.id">
          <div class="pack">
            <strong>{{ mod.id }}</strong>
            <NTag size="small" :bordered="false">{{ mod.version }}</NTag>
            <code :title="mod.digest">{{ mod.digest }}</code>
            <NButton text :aria-label="t('packages.digest')" @click="copy(mod.digest)"
              ><NIcon><CopyOutline /></NIcon
            ></NButton>
          </div>
          <NTag v-if="active?.mods.includes(mod.id)" type="success" :bordered="false">{{
            t('packages.active')
          }}</NTag>
        </section>
      </NTabPane>
      <NTabPane name="resources" :tab="t('packages.resources')">
        <p>{{ t(active ? 'packages.detail' : 'packages.configure') }}</p>
        <NEmpty v-if="!status.resources.length" :description="t('packages.empty')" />
        <section v-for="r in status.resources" :key="r.id" class="spread wrap">
          <div class="row wrap">
            <strong>{{ r.id }}</strong
            ><NTag size="small" :bordered="false">{{ r.version }}</NTag>
          </div>
          <span class="detail" v-if="active && !r.compatible">{{
            t('packages.incompatible')
          }}</span>
          <NSwitch
            v-else-if="active"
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
