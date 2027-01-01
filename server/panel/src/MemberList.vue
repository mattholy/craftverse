<script setup lang="ts">
import { computed, ref } from 'vue'
import {
  NCard,
  NInput,
  NButton,
  NIcon,
  NCheckbox,
  NModal,
  NTag,
  NEmpty,
  NSelect,
  NAvatar,
} from 'naive-ui'
import { CopyOutline, SearchOutline } from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Status, permissions, type Member } from './panel'

const { status } = defineProps<{ status: Status }>()
const { t } = useI18n()
const { act, pending, copy, confirm } = usePanel()
const filter = ref('all')
const search = ref('')
const editing = ref<Member>()
const selected = ref({ build: false, chat: false })
const options = computed(() =>
  ['all', 'online', 'offline', 'banned'].map((key) => ({ label: t('members.' + key), value: key })),
)
function state(member: Member) {
  return member.banned ? 'banned' : member.online ? 'online' : 'offline'
}
const shown = computed(() =>
  status.members.filter(
    (m) =>
      (filter.value === 'all' || state(m) === filter.value) &&
      [m.id, m.name].some((x) => x.toLowerCase().includes(search.value.toLowerCase().trim())),
  ),
)
function edit(m: Member) {
  editing.value = m
  selected.value = {
    build: m.permissions.includes(permissions.build),
    chat: m.permissions.includes(permissions.chat),
  }
}
async function update() {
  const ids = (Object.keys(permissions) as (keyof typeof permissions)[])
    .filter((k) => selected.value[k])
    .map((k) => permissions[k])
  if (await act('member', { id: editing.value?.id, action: 'permissions', permissions: ids }))
    editing.value = undefined
}
function moderate(action: 'kick' | 'ban' | 'unban', m: Member) {
  confirm(
    t('members.' + action),
    t('members.' + action + 'Hint', { name: m.name, id: m.id }),
    () => act('member', { action, id: m.id }),
    action !== 'unban',
  )
}
</script>
<template>
  <NCard v-if="!status.active">
    <NEmpty :description="t('errors.noWorld')" />
  </NCard>
  <NCard v-else>
    <div class="row filters">
      <NInput
        v-model:value="search"
        clearable
        :placeholder="t('members.search')"
        :input-props="{ 'aria-label': t('members.search') }"
        ><template #prefix
          ><NIcon><SearchOutline /></NIcon></template
      ></NInput>
      <NSelect
        v-model:value="filter"
        :aria-label="t('members.filter')"
        :options="options"
        style="width: 145px; flex: none"
      />
    </div>
    <NEmpty
      v-if="!shown.length"
      :description="t(status.members.length ? 'members.noMatch' : 'members.empty')"
    />
    <div v-for="m in shown" :key="m.id" class="spread member wrap">
      <div class="row summary">
        <NAvatar :size="40" color="#e6f3ed" style="color: #216951; flex: none">{{
          [...m.name][0]
        }}</NAvatar>
        <div class="description">
          <div class="row wrap">
            <strong>{{ m.name }}</strong>
            <NTag
              size="small"
              round
              :bordered="false"
              :type="m.banned ? 'error' : m.online ? 'success' : 'default'"
              >{{ t('members.' + state(m)) }}</NTag
            >
            <span v-if="!m.banned" class="detail">{{
              t(m.permissions.includes(permissions.build) ? 'members.builder' : 'members.visitor')
            }}</span>
          </div>
          <div class="row id">
            <code :title="m.id">{{ m.id }}</code>
            <NButton text :aria-label="t('members.copy')" @click="copy(m.id)"
              ><NIcon size="16"><CopyOutline /></NIcon
            ></NButton>
          </div>
        </div>
      </div>
      <div class="row wrap">
        <NButton size="small" v-if="!m.banned" @click="edit(m)" :disabled="!!pending">{{
          t('members.permissions')
        }}</NButton>
        <NButton size="small" v-if="m.online" @click="moderate('kick', m)" :disabled="!!pending">{{
          t('members.kick')
        }}</NButton>
        <NButton
          size="small"
          :type="m.banned ? 'primary' : 'error'"
          ghost
          @click="moderate(m.banned ? 'unban' : 'ban', m)"
          :disabled="!!pending"
          >{{ t(m.banned ? 'members.unban' : 'members.ban') }}</NButton
        >
      </div>
    </div>
  </NCard>
  <NModal
    preset="card"
    :show="!!editing"
    :title="t('members.permissions')"
    style="width: min(430px, 92vw)"
    @update:show="editing = undefined"
  >
    <template v-if="editing">
      <strong>{{ editing.name }}</strong>
      <code class="key">{{ editing.id }}</code>
      <div v-for="(id, k) in permissions" :key="id" class="permission">
        <NCheckbox v-model:checked="selected[k]">{{ t('members.' + k) }}</NCheckbox>
        <code>{{ id }}</code>
      </div>
    </template>
    <template #footer>
      <div class="row" style="justify-content: flex-end">
        <NButton @click="editing = undefined">{{ t('common.cancel') }}</NButton>
        <NButton type="primary" @click="update" :loading="!!pending">{{
          t('common.apply')
        }}</NButton>
      </div>
    </template>
  </NModal>
</template>
<style scoped>
.summary {
  max-width: 100%;
  min-width: 0;
  flex: 1 1 290px;
  gap: 14px;
}
.description {
  min-width: 0;
  overflow-wrap: anywhere;
}
.filters {
  max-width: 590px;
  margin-bottom: 14px;
}
.member {
  padding: 18px 0;
  border-top: 1px solid #e6ece9;
}
.member:last-child {
  padding-bottom: 0;
}
.id code {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
.key {
  display: block;
  overflow-wrap: anywhere;
  margin-bottom: 22px;
}
.permission {
  display: flex;
  flex-direction: column;
  gap: 2px;
  margin-top: 16px;
}
.n-empty {
  padding: 50px 0;
}
@media (max-width: 540px) {
  .filters {
    flex-wrap: wrap;
  }
}
</style>
