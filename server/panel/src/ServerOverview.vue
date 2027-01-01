<script setup lang="ts">
import { computed } from 'vue'
import { NButton, NCard, NIcon, NEmpty, NTag } from 'naive-ui'
import {
  DownloadOutline,
  EarthOutline,
  RefreshOutline,
  SaveOutline,
  CopyOutline,
  PeopleOutline,
  LayersOutline,
  PulseOutline,
  ChevronForwardOutline,
  TimeOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { usePanel, type Status } from './panel'
import WorldArt from './WorldArt.vue'
import ChatLine from './ChatLine.vue'

const { status } = defineProps<{ status: Status }>()
const { t, te } = useI18n()
const { page, profile, active, samples, copy, time, confirm, act, pending } = usePanel()
const loaded = computed(() => {
  const world = active.value
  if (!world) return 0
  return (
    (profile.value?.packages.length ?? 0) +
    world.mods.length +
    world.resources.length +
    world.shaders.length
  )
})
const uptime = computed(() => {
  const seconds = Math.floor(status.uptime)
  const hours = Math.floor(seconds / 3600)
  const minutes = Math.floor((seconds % 3600) / 60)
  return hours
    ? t('overview.hours', { hours, minutes })
    : t('overview.minutes', { minutes, seconds: seconds % 60 })
})
const path = computed(() =>
  samples.value
    .map(
      (v, i, a) =>
        (i ? 'L' : 'M') + (120 - (a.length - 1 - i) * 3) + ' ' + (39 - 36 * Math.min(1, v / 20)),
    )
    .join(' '),
)
function restart() {
  confirm(t('overview.restart'), t('overview.reason'), () => act('restart'), true)
}
</script>
<template>
  <NCard class="hero" :bordered="false">
    <WorldArt />
    <div class="world">
      <div class="row wrap">
        <NTag :type="active ? 'success' : 'default'" :bordered="false" round size="small">{{
          t(active ? 'worlds.running' : 'worlds.idle')
        }}</NTag>
        <span class="row" v-if="active"
          ><NIcon><TimeOutline /></NIcon>{{ t('overview.uptime', { duration: uptime }) }}</span
        >
      </div>
      <h2>{{ active?.name ?? t('worlds.waiting') }}</h2>
      <p v-if="!active">{{ t(status.worlds.length ? 'worlds.waitHint' : 'worlds.firstHint') }}</p>
      <div class="row wrap">
        <NButton :type="active ? 'default' : 'primary'" size="small" @click="page = 'worlds'">
          <template #icon
            ><NIcon><EarthOutline /></NIcon></template
          >{{ t('nav.worlds') }}
        </NButton>
        <NButton :type="active ? 'primary' : 'default'" size="small" @click="copy(status.address)">
          <template #icon
            ><NIcon><CopyOutline /></NIcon></template
          >{{ t('overview.copy') }}
        </NButton>
      </div>
    </div>
  </NCard>
  <div class="metrics">
    <NCard>
      <div class="row">
        <NIcon size="18"><PeopleOutline /></NIcon>{{ t('overview.online') }}
      </div>
      <div class="stat">
        <b>{{ status.online }}</b
        ><span>{{ t('overview.total', { count: status.members.length }) }}</span>
      </div>
    </NCard>
    <NCard>
      <div class="row">
        <NIcon size="18"><PulseOutline /></NIcon>{{ t('overview.tps') }}
      </div>
      <div class="stat">
        <b>{{ active ? Number(status.tps.toFixed(1)) : '—' }}</b>
        <svg
          v-if="active && samples.length > 1"
          aria-hidden="true"
          width="110"
          height="36"
          viewBox="0 0 120 42"
        >
          <path
            :d="path"
            stroke="#238a63"
            stroke-width="2.4"
            stroke-linecap="round"
            stroke-linejoin="round"
            fill="none"
          />
        </svg>
      </div>
    </NCard>
    <NCard>
      <div class="row">
        <NIcon size="18"><LayersOutline /></NIcon>{{ t('overview.packages') }}
      </div>
      <div class="stat">
        <b>{{ loaded }}</b>
      </div>
    </NCard>
  </div>
  <NCard v-if="active" class="operations">
    <div class="spread wrap">
      <strong>{{ t('overview.actions') }}</strong>
      <div class="row wrap">
        <NButton :loading="pending === 'save'" :disabled="!!pending" @click="act('save')">
          <template #icon
            ><NIcon><SaveOutline /></NIcon></template
          >{{ t('overview.save') }}
        </NButton>
        <NButton
          :loading="pending === 'export'"
          :disabled="!!pending"
          @click="act('export', { id: active.id })"
        >
          <template #icon
            ><NIcon><DownloadOutline /></NIcon></template
          >{{ t('overview.export') }}
        </NButton>
        <NButton type="warning" ghost :disabled="!!pending" @click="restart">
          <template #icon
            ><NIcon><RefreshOutline /></NIcon></template
          >{{ t('overview.restart') }}
        </NButton>
      </div>
    </div>
  </NCard>
  <div class="feeds">
    <NCard :title="t('overview.recent')">
      <template #header-extra>
        <NButton text type="primary" @click="page = 'chat'"
          >{{ t('overview.open') }}<NIcon><ChevronForwardOutline /></NIcon
        ></NButton>
      </template>
      <NEmpty v-if="!status.chat.length" :description="t('chat.empty')" />
      <ChatLine v-for="(item, i) in status.chat.slice(-4)" :key="i" :item="item" />
    </NCard>
    <NCard :title="t('overview.history')">
      <NEmpty v-if="!status.audit.length" :description="t('overview.noHistory')" />
      <div
        class="activity"
        v-for="(record, i) of [...status.audit].sort((a, b) => b.at - a.at).slice(0, 6)"
        :key="i"
      >
        <NTag size="small" :bordered="false" :type="record.source === 'web' ? 'success' : 'info'">{{
          t(record.source === 'web' ? 'security.web' : 'security.mcp')
        }}</NTag>
        <span>{{
          t(te('audit.' + record.action) ? 'audit.' + record.action : 'audit.other')
        }}</span>
        <time>{{ time(record.at) }}</time>
      </div>
    </NCard>
  </div>
</template>
<style scoped>
.hero {
  background: linear-gradient(105deg, #e3f1e5, #cae7e0);
  position: relative;
  overflow: hidden;
}
.world {
  position: relative;
  max-width: 65%;
  margin: 5px 3px;
  color: #426157;
}
.world h2 {
  font-weight: 650;
  font-size: clamp(21px, 2vw, 29px);
  margin: 8px 0 16px;
  overflow-wrap: anywhere;
  line-height: 1.3;
}
.world p {
  display: block;
  margin-bottom: 16px;
  overflow-wrap: anywhere;
  color: #3b604f;
}
.hero svg.island {
  position: absolute;
  right: 1%;
  width: 36%;
  top: 50%;
  transform: translateY(-36%);
  max-width: 244px;
  pointer-events: none;
}
.metrics,
.feeds {
  display: grid;
  grid-template-columns: repeat(3, minmax(0, 1fr));
  gap: 16px;
}
.metrics .row {
  color: #576b65;
}
.metrics .row i {
  color: #247a5b;
}
.stat {
  display: flex;
  gap: 14px;
  align-items: baseline;
  color: #647670;
  overflow: hidden;
}
.stat b {
  font-size: 30px;
  color: #1c352e;
  font-weight: 610;
  line-height: 1.4;
  padding-top: 6px;
  font-variant-numeric: tabular-nums;
}
.stat svg {
  margin-left: auto;
  align-self: center;
  max-width: 55%;
}
.feeds {
  grid-template-columns: minmax(0, 1.2fr) minmax(0, 1fr);
}
.activity {
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 8px 0;
}
.activity time {
  margin-left: auto;
}
.n-empty {
  padding: 34px 0;
}
@media (max-width: 960px) {
  .feeds {
    grid-template-columns: 1fr;
  }
}
@media (max-width: 680px) {
  .metrics {
    gap: 8px;
  }
  .metrics .row {
    font-size: 12px;
    gap: 4px;
  }
  .metrics i {
    display: none;
  }
  .stat b {
    font-size: 24px;
  }
  .stat span,
  .stat svg {
    display: none;
  }
  .metrics :deep(.n-card__content) {
    padding: 12px;
  }
  .operations strong {
    display: none;
  }
  .operations .row {
    display: grid;
    grid-template-columns: repeat(3, 1fr);
    width: 100%;
    gap: 6px;
  }
  .operations :deep(.n-button) {
    padding: 6px;
    font-size: 13px;
    min-width: 0;
  }
  .operations :deep(.n-button__icon) {
    display: none;
  }
  .operations :deep(.n-card__content) {
    padding: 10px;
  }
  .hero svg.island {
    width: 43%;
    right: -4%;
    transform: translateY(-48%);
  }
  .world {
    margin: 0;
  }
  .world h2 {
    font-size: 18px;
    text-wrap: balance;
  }
}
</style>
