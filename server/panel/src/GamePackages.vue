<script setup lang="ts">
import { computed, ref, shallowRef, watch } from 'vue'
import { modList, selectedMods, packOrder, type VisualKind } from './worldPacks'
import PackageInstall from './PackageInstall.vue'
import PackTransfer from './PackTransfer.vue'
import DefaultResource from './DefaultResource.vue'
import { NButton, NCard, NTag, NSwitch, NEmpty, NTabs, NTabPane, NIcon } from 'naive-ui'
import { CopyOutline, CloudUploadOutline, LogoGithub, OptionsOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { type Slot, type Status, usePanel } from './panel'
const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { pending, copy, act, active } = usePanel()
const mods = computed(() => modList(status))
const activated = computed(() => active.value && selectedMods(status, active.value))
const installer = ref<'local' | 'github'>()
const editor = shallowRef<{ kind: VisualKind; previous: Slot }>()
watch(
  () => status.active,
  () => {
    editor.value = undefined
  },
)
const visuals = computed(() => {
  const kinds: VisualKind[] = ['resources', 'shaders']
  return kinds.map((kind) => {
    const ordered = packOrder(kind, active.value?.[kind] ?? [])
    const packs = status[kind].map((p) => ({
      id: p.id,
      version: p.version,
      compatible: !('compatible' in p) || p.compatible,
    }))
    const groups = [
      {
        key: 'active',
        items: packs
          .filter((p) => ordered.includes(p.id))
          .sort((a, b) => ordered.indexOf(a.id) - ordered.indexOf(b.id)),
      },
      { key: 'available', items: packs.filter((p) => !ordered.includes(p.id)) },
    ]
    return { kind, groups, count: packs.length }
  })
})
async function save(previous: Slot, kind: VisualKind, ids: string[]) {
  if (previous.id !== active.value?.id) return
  const { id, name, profile, mods, resources, shaders } = previous
  if (await act('edit', { id, name, profile, mods, resources, shaders, previous, [kind]: ids }))
    editor.value = undefined
}
function toggle(kind: VisualKind, id: string, enabled: boolean) {
  if (!active.value) return
  if (kind === 'resources') return act('resource', { id, enabled })
  return save(active.value, kind, enabled ? [id] : [])
}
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
  <PackTransfer
    v-if="editor"
    :kind="editor.kind"
    :status="status"
    :selected="editor.previous[editor.kind]"
    running
    :saving="!!pending"
    :confirm-text="t('common.apply')"
    @cancel="editor = undefined"
    @apply="(ids) => editor && save(editor.previous, editor.kind, ids)"
  />
  <NCard>
    <NTabs type="line" animated>
      <NTabPane name="mods" :tab="t('packages.mods')">
        <p>{{ t('packages.installed') }}</p>
        <NEmpty v-if="!mods.length" :description="t('packages.noMods')" />
        <section v-for="mod in mods" :key="mod.id">
          <div class="pack">
            <strong>{{ mod.id }}</strong>
            <NTag size="small" :bordered="false">{{ mod.version }}</NTag>
            <code :title="mod.digest">{{ mod.digest }}</code>
            <NButton text :aria-label="t('packages.digest')" @click="copy(mod.digest)"
              ><NIcon><CopyOutline /></NIcon
            ></NButton>
          </div>
          <NTag v-if="activated?.includes(mod.id)" type="success" :bordered="false">{{
            t('packages.active')
          }}</NTag>
        </section>
      </NTabPane>
      <NTabPane
        v-for="{ kind, groups, count } in visuals"
        :key="kind"
        :name="kind"
        :tab="t('packages.' + kind)"
      >
        <div class="spread wrap">
          <div>
            <p>{{ t(kind === 'resources' ? 'worlds.order' : 'worlds.shaderHint') }}</p>
            <p class="detail">{{ t(active ? 'packages.recheck' : 'packages.configure') }}</p>
          </div>
          <NButton
            v-if="active"
            :disabled="!!pending || !count"
            @click="editor = { kind, previous: active }"
          >
            <template #icon
              ><NIcon><OptionsOutline /></NIcon
            ></template>
            {{ t(kind === 'resources' ? 'packages.arrange' : 'packages.selectShader') }}
          </NButton>
        </div>
        <template v-for="group in groups" :key="group.key">
          <section
            v-if="group.items.length || (active && group.key === 'active' && kind === 'resources')"
          >
            <div class="row wrap">
              <strong>{{ t('transfer.' + group.key) }}</strong>
              <NTag size="small" :bordered="false">{{ group.items.length }}</NTag>
              <span v-if="group.key === 'active'" class="detail">{{ active?.name }}</span>
            </div>
            <ul :data-testid="kind + '-' + group.key" :aria-label="t('transfer.' + group.key)">
              <li v-for="p in group.items" :key="p.id" :data-value="p.id" class="spread wrap">
                <div class="row wrap">
                  <strong>{{ p.id }}</strong>
                  <NTag size="small" :bordered="false">{{ p.version }}</NTag>
                </div>
                <span class="detail" v-if="active && !p.compatible">{{
                  t('packages.incompatible')
                }}</span>
                <NSwitch
                  v-else-if="active"
                  :value="group.key === 'active'"
                  :disabled="!!pending"
                  :aria-label="t('packages.toggle', { id: p.id })"
                  @update:value="(enabled) => toggle(kind, p.id, enabled)"
                />
              </li>
              <DefaultResource v-if="group.key === 'active' && kind === 'resources'" />
            </ul>
          </section>
        </template>
        <NEmpty
          v-if="!count"
          :description="t(kind === 'resources' ? 'packages.empty' : 'packages.noShaders')"
        />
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
ul {
  margin: 10px 0 0;
  padding: 0;
  list-style: none;
}
li[data-value] {
  padding: 12px 10px;
}
li strong {
  font-size: 14px;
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
