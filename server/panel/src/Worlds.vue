<script setup lang="ts">
import { ref } from 'vue'
import { NButton, NCard, NIcon, NTag, NEmpty, NProgress } from 'naive-ui'
import {
  AddOutline,
  CreateOutline,
  CubeOutline,
  ColorPaletteOutline,
  SunnyOutline,
  CloudUploadOutline,
  PlayOutline,
  StopOutline,
  DownloadOutline,
  TrashOutline,
  CopyOutline,
  SwapHorizontalOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Slot, type Status } from './panel'
import { selectedMods } from './worldPacks'
import WorldForm from './WorldForm.vue'
const { status } = defineProps<{ status: Status }>()
const { act, active, confirm, pending, copy } = usePanel()
const { t } = useI18n()
const editor = ref<'create' | 'import' | Slot>()
function run(world: Slot, action: 'start' | 'delete' | 'stop') {
  const execute = () => act(action, { id: world.id })
  const name = world.name
  if (action === 'start') {
    if (!active.value) return void execute()
    return confirm(
      t('worlds.switch'),
      t('worlds.confirmSwitch', { current: active.value.name, name }),
      execute,
    )
  }
  const deleting = action === 'delete'
  confirm(
    t('worlds.' + action),
    t(deleting ? 'worlds.confirmDelete' : 'worlds.confirmStop', { name }),
    execute,
    deleting,
  )
}
</script>
<template>
  <NCard>
    <div class="spread wrap">
      <div>
        <div class="row">
          <strong>{{ t('worlds.slots', { count: status.worlds.length }) }}</strong>
          <NProgress
            type="line"
            color="#167153"
            :percentage="status.worlds.length * 20"
            :show-indicator="false"
            :height="6"
            style="width: 90px"
          />
        </div>
        <p>{{ t(status.worlds.length === 5 ? 'errors.worldLimit' : 'worlds.hint') }}</p>
      </div>
      <div class="row wrap">
        <NButton :disabled="!!pending || status.worlds.length >= 5" @click="editor = 'import'">
          <template #icon
            ><NIcon><CloudUploadOutline /></NIcon></template
          >{{ t('worlds.import') }}
        </NButton>
        <NButton
          type="primary"
          :disabled="!!pending || status.worlds.length >= 5"
          @click="editor = 'create'"
        >
          <template #icon
            ><NIcon><AddOutline /></NIcon></template
          >{{ t('worlds.create') }}
        </NButton>
      </div>
    </div>
    <p v-if="status.worlds.length" class="detail">{{ t('worlds.exportHint') }}</p>
    <NEmpty
      v-if="!status.worlds.length"
      :description="t('worlds.empty')"
      style="padding: 60px 0 40px"
    >
      <template #extra
        ><p>{{ t('worlds.firstHint') }}</p></template
      >
    </NEmpty>
  </NCard>
  <NCard
    v-for="world in status.worlds"
    :key="world.id"
    class="slot"
    :class="{ live: status.active === world.id }"
  >
    <div class="spread wrap">
      <div class="details">
        <div class="row wrap">
          <span class="detail">{{ t('worlds.slot', { index: world.number }) }}</span>
          <NTag
            :bordered="false"
            size="small"
            :type="status.active === world.id ? 'success' : 'default'"
            >{{ t(status.active === world.id ? 'worlds.running' : 'worlds.stopped') }}</NTag
          >
          <NButton
            text
            :title="t('worlds.slotId')"
            :aria-label="t('worlds.slotId')"
            @click="copy(world.id)"
          >
            <template #icon
              ><NIcon><CopyOutline /></NIcon
            ></template>
          </NButton>
        </div>
        <h2>{{ world.name }}</h2>
        <div class="row wrap">
          <span>{{ t('worlds.' + world.mode) }}</span>
          <span
            >{{ t('worlds.seed') }} <code>{{ world.seed }}</code></span
          >
        </div>
        <div class="row wrap packs">
          <NTag size="small" :bordered="false">
            <template #icon
              ><NIcon><CubeOutline /></NIcon
            ></template>
            {{ t('worlds.modsActive', { count: selectedMods(status, world).length }) }}
          </NTag>
          <NTag size="small" :bordered="false">
            <template #icon
              ><NIcon><ColorPaletteOutline /></NIcon
            ></template>
            {{ t('worlds.resourcesActive', { count: world.resources.length }) }}
          </NTag>
          <NTag size="small" :bordered="false">
            <template #icon
              ><NIcon><SunnyOutline /></NIcon
            ></template>
            {{ t('worlds.shadersActive', { count: world.shaders.length }) }}
          </NTag>
        </div>
      </div>
      <div class="row wrap actions">
        <NButton
          v-if="status.active === world.id"
          type="warning"
          secondary
          :disabled="!!pending"
          @click="run(world, 'stop')"
        >
          <template #icon
            ><NIcon><StopOutline /></NIcon></template
          >{{ t('worlds.stop') }}
        </NButton>
        <NButton v-else type="primary" :disabled="!!pending" @click="run(world, 'start')">
          <template #icon
            ><NIcon><SwapHorizontalOutline v-if="active" /><PlayOutline v-else /></NIcon></template
          >{{ t(active ? 'worlds.switch' : 'worlds.start') }}
        </NButton>
        <NButton :disabled="!!pending" @click="editor = world">
          <template #icon
            ><NIcon><CreateOutline /></NIcon
          ></template>
          {{ t('worlds.editButton') }}
        </NButton>
        <NButton :disabled="!!pending" @click="act('export', { id: world.id })">
          <template #icon
            ><NIcon><DownloadOutline /></NIcon></template
          >{{ t('worlds.export') }}
        </NButton>
        <NButton
          quaternary
          type="error"
          :disabled="!!pending || status.active === world.id"
          @click="run(world, 'delete')"
        >
          <template #icon
            ><NIcon><TrashOutline /></NIcon></template
          >{{ t('worlds.delete') }}
        </NButton>
      </div>
    </div>
  </NCard>
  <WorldForm
    v-if="editor"
    :operation="typeof editor === 'string' ? editor : 'edit'"
    :world="typeof editor === 'string' ? undefined : editor"
    :status="status"
    @close="editor = undefined"
  />
</template>
<style scoped>
.live {
  border-color: #90c9b4;
  box-shadow: inset 4px 0 #167153;
}
.details {
  min-width: 0;
  overflow-wrap: anywhere;
}
h2 {
  font-size: 21px;
  margin: 6px 0 3px;
}
p,
.packs {
  margin-top: 8px;
}
.packs :deep(.n-tag) {
  max-width: 100%;
  white-space: normal;
  height: auto;
  min-height: 24px;
}
@media (max-width: 680px) {
  .actions {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    width: 100%;
  }
}
</style>
