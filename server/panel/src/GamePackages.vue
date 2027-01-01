<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { modList, selectedMods, packKey, packOrder, type VisualKind } from './worldPacks'
import PackageInstall from './PackageInstall.vue'
import DefaultResource from './DefaultResource.vue'
import PackDescription from '../../../shared/cvpack/PackDescription.vue'
import { archive } from '../../../shared/cvpack/archive'
import { github, type Files } from '../../../shared/cvpack/source'
import { compareVersions, metadata, normalize, updateUrl } from '../../../shared/cvpack/manifest'
import {
  NButton,
  NCard,
  NTag,
  NEmpty,
  NButtonGroup,
  NIcon,
  NInput,
  NTooltip,
  useMessage,
} from 'naive-ui'
import {
  CopyOutline,
  CloudUploadOutline,
  LogoGithub,
  CubeOutline,
  SearchOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { type Status, usePanel } from './panel'

type Kind = 'mods' | VisualKind
type Upload = {
  id: string
  target: string
  version: string
  kind: 'mod' | 'resource' | 'shader'
  revision: string
  size: number
  info: {
    name: string
    icon: string
    author?: string
    short_desc: string
    description?: string
    repo?: string
  }
}
type Pack = {
  kind: Kind
  key: string
  id: string
  version: string
  digest?: string
  compatible?: boolean
  upload?: Upload
  enabled: boolean
}
const { status } = defineProps<{ status: Status }>()
const { t, locale } = useI18n()
const { pending, copy, act, active, readPackages, confirm } = usePanel()
const message = useMessage()
const installer = ref<'local' | 'github'>()
const tab = ref<'mods' | 'resources'>('mods')
const search = ref('')
const selected = ref('')
const uploads = shallowRef<Upload[]>([])
const checks = ref<Record<string, string>>({})
const checking = ref(false)
const controller = new AbortController()
onUnmounted(() => controller.abort())
watch(tab, () => {
  search.value = ''
  selected.value = ''
})
// Don't include artwork or descriptions in repeated SSE snapshots.
watch(
  () => status.revisions.join(','),
  async (key, _, cleanup) => {
    let stale = false
    cleanup(() => {
      stale = true
    })
    uploads.value = uploads.value.filter((u) => status.revisions.includes(u.revision))
    if (!key) return
    const list = await readPackages('packageDetails')
    if (!stale && list) uploads.value = list
  },
  { immediate: true },
)

const catalog = computed(() => {
  const activated = active.value && selectedMods(status, active.value)
  const result: Pack[] = modList(status).map((p) => ({
    ...p,
    key: packKey(status, p),
    kind: 'mods',
    enabled: !!activated?.includes(packKey(status, p)),
  }))
  for (const kind of ['resources', 'shaders'] as const) {
    const ordered = packOrder(kind, active.value?.[kind] ?? [])
    const packs = status[kind].map((p) => {
      const key = packKey(status, p)
      return { ...p, key, kind, enabled: ordered.includes(key) }
    })
    result.push(
      ...packs
        .filter((p) => p.enabled)
        .sort((a, b) => ordered.indexOf(a.key) - ordered.indexOf(b.key)),
      ...packs.filter((p) => !p.enabled),
    )
  }
  for (const p of result)
    p.upload = uploads.value.find(
      (u) => u.target === p.id && u.version === p.version && u.kind + 's' === p.kind,
    )
  return result
})
const filtered = computed(() =>
  catalog.value.filter((p) => {
    if ((p.kind === 'mods') !== (tab.value === 'mods')) return false
    const data = p.upload?.info
    return [p.id, p.version, data?.author, data?.short_desc, data?.name]
      .join(' ')
      .toLowerCase()
      .includes(search.value.trim().toLowerCase())
  }),
)
const groups = computed(() => {
  const entries: { kind: Kind; group: string; items: Pack[]; base: boolean }[] = []
  for (const kind of tab.value === 'mods'
    ? (['mods'] as const)
    : (['resources', 'shaders'] as const)) {
    for (const group of ['active', 'available']) {
      const items = filtered.value.filter(
        (p) => p.kind === kind && p.enabled === (group === 'active'),
      )
      const base = kind === 'resources' && !!active.value && group === 'active' && !search.value
      if (items.length || base) entries.push({ kind, group, items, base })
    }
  }
  return entries
})
const key = (p: Pack) => p.kind + '/' + p.key
const current = computed(
  () => filtered.value.find((p) => key(p) === selected.value) ?? filtered.value[0],
)
const upload = computed(() => current.value?.upload)
const stats = computed(() => {
  const visible = uploads.value.filter((p) => (tab.value === 'mods') === (p.kind === 'mod'))
  return {
    count: visible.length,
    bytes: visible.reduce((sum, p) => sum + p.size, 0).toLocaleString(locale.value),
  }
})
const worlds = computed(() => {
  const p = current.value
  if (!p) return []
  return status.worlds
    .filter((w) => (p.kind === 'mods' ? selectedMods(status, w) : w[p.kind]).includes(p.key))
    .map((w) => w.name)
})
function reference({ id, revision }: Upload) {
  return { id, revision }
}
function remove(item: Upload) {
  confirm(
    t('packages.uninstall'),
    t('packages.removeHint', { name: item.info.name, version: item.version }),
    () => act('uninstall', reference(item)),
    true,
  )
}
async function download(item: Upload, version: string) {
  const files: Files | undefined = await readPackages('packageFiles', reference(item))
  if (!files || controller.signal.aborted) return
  try {
    const url = URL.createObjectURL(
      new Blob([archive(files)], { type: 'application/octet-stream' }),
    )
    const link = document.createElement('a')
    link.href = url
    link.download = item.id + '-' + version + '.cvpack'
    link.click()
    setTimeout(() => URL.revokeObjectURL(url), 30000)
  } catch {
    message.error(t('errors.packageSize'))
  }
}
async function check(item: Upload, version: string) {
  const source = updateUrl(item.info.repo)
  if (!source || checking.value) return
  checking.value = true
  try {
    const files = await github(
      source,
      AbortSignal.any([controller.signal, AbortSignal.timeout(90000)]),
    )
    const candidate = metadata(files)
    if (!candidate || candidate.id !== item.id || updateUrl(candidate.repo) !== source)
      throw new Error()
    normalize(files)
    if (controller.signal.aborted || !status.revisions.includes(item.revision)) return
    const expected = checks.value[item.revision]
    if (
      compareVersions(candidate.version, version) <= 0 ||
      uploads.value.some((u) => u.id === item.id && u.version === candidate.version)
    ) {
      delete checks.value[item.revision]
      message.info(t('packages.current'))
    } else if (expected === candidate.version) {
      confirm(
        t('packages.update'),
        t('packages.updateHint', { name: item.info.name, version: expected, source }),
        async () => {
          const installed = await act('update', { ...reference(item), files, github: source })
          if (installed) delete checks.value[item.revision]
          return installed
        },
      )
    } else {
      checks.value[item.revision] = candidate.version
      message.info(t('packages.newVersion', { version: candidate.version }))
    }
  } catch {
    if (!controller.signal.aborted) message.error(t('errors.github'))
  } finally {
    checking.value = false
  }
}
</script>

<template>
  <PackageInstall v-if="installer" :origin="installer" @close="installer = undefined" />
  <NCard>
    <p>{{ t('packages.manage') }}</p>
    <NButtonGroup class="filters" :aria-label="t('nav.packages')">
      <NButton
        v-for="kind in ['mods', 'resources'] as const"
        :key="kind"
        :type="tab === kind ? 'primary' : 'default'"
        :aria-pressed="tab === kind"
        :data-name="kind"
        @click="tab = kind"
        >{{ t('packages.' + kind) }}</NButton
      >
    </NButtonGroup>
    <div class="browser">
      <div class="catalog">
        <NInput
          v-model:value="search"
          clearable
          :placeholder="t('packages.search')"
          :input-props="{ 'aria-label': t('packages.search') }"
        >
          <template #prefix
            ><NIcon><SearchOutline /></NIcon
          ></template>
        </NInput>
        <div class="list">
          <section v-for="{ kind, group, items, base } in groups" :key="kind + group">
            <div class="row wrap detail">
              <strong>{{ t('packages.' + kind) }}</strong>
              {{ t('transfer.' + group) }} · {{ items.length }}
            </div>
            <ul :data-testid="kind + '-' + group" :aria-label="t('transfer.' + group)">
              <li
                v-for="p in items"
                :key="p.key"
                :data-value="p.key"
                :class="{ chosen: current === p }"
              >
                <button
                  type="button"
                  class="pack"
                  :aria-pressed="current === p"
                  @click="selected = key(p)"
                >
                  <span class="art">
                    <img v-if="p.upload" :src="p.upload.info.icon" alt="" />
                    <NIcon v-else size="24"><CubeOutline /></NIcon>
                    <i
                      v-if="p.upload && checks[p.upload.revision]"
                      :aria-label="t('packages.newVersion', { version: checks[p.upload.revision] })"
                      role="img"
                    />
                  </span>
                  <span>
                    <strong>{{ p.upload?.info.name ?? p.id }}</strong>
                    <span class="detail">{{
                      [p.upload?.info.author, p.version].filter(Boolean).join(' · ')
                    }}</span>
                    <NTooltip v-if="p.upload">
                      <template #trigger
                        ><span class="summary">{{ p.upload.info.short_desc }}</span></template
                      >
                      {{ p.upload.info.short_desc }}
                    </NTooltip>
                  </span>
                </button>
              </li>
              <DefaultResource v-if="base" />
            </ul>
          </section>
          <NEmpty
            v-if="!filtered.length"
            :description="
              t(search ? 'members.noMatch' : tab === 'mods' ? 'packages.noMods' : 'packages.empty')
            "
          />
        </div>
        <div class="row wrap">
          <NButton type="primary" :disabled="!!pending" @click="installer = 'local'">
            <template #icon
              ><NIcon><CloudUploadOutline /></NIcon></template
            >{{ t('packages.local') }}
          </NButton>
          <NButton :disabled="!!pending" @click="installer = 'github'">
            <template #icon
              ><NIcon><LogoGithub /></NIcon></template
            >{{ t('packages.github') }}
          </NButton>
        </div>
      </div>
      <div class="details">
        <div v-if="current" class="body">
          <div class="row wrap">
            <h2>{{ upload?.info.name ?? current.id }}</h2>
            <NTag v-if="current.enabled" type="success" :bordered="false">{{
              t('packages.active')
            }}</NTag>
          </div>
          <p class="detail">{{ current.id }} · {{ current.version }}</p>
          <div v-if="current.digest" class="row">
            <code :title="current.digest">{{ current.digest }}</code>
            <NButton text :aria-label="t('packages.digest')" @click="copy(current.digest)"
              ><NIcon><CopyOutline /></NIcon
            ></NButton>
          </div>
          <p v-if="upload">{{ upload.info.short_desc }}</p>
          <PackDescription v-if="upload?.info.description" :text="upload.info.description" />
          <p v-if="active && current.compatible === false">{{ t('packages.incompatible') }}</p>
          <p v-if="worlds.length" class="detail">
            {{ t('packages.inUse', { worlds: worlds.join(', ') }) }}
          </p>
        </div>
        <footer>
          <div v-if="upload && current" class="row wrap">
            <NButton
              v-if="updateUrl(upload.info.repo)"
              :disabled="!!pending"
              :loading="checking"
              @click="check(upload, current.version)"
              >{{ t(checks[upload.revision] ? 'packages.update' : 'packages.check') }}</NButton
            >
            <NButton :disabled="!!pending" @click="download(upload, current.version)">{{
              t('packages.export')
            }}</NButton>
            <NButton
              :disabled="!!pending || worlds.length > 0"
              type="error"
              secondary
              @click="remove(upload)"
              >{{ t('packages.uninstall') }}</NButton
            >
          </div>
          <p class="detail">
            {{ t('packages.summary', { ...stats, worlds: worlds.length }) }}
          </p>
          <p class="detail">
            {{ t(tab === 'mods' ? 'packages.installed' : 'packages.configure') }}
          </p>
        </footer>
      </div>
    </div>
  </NCard>
</template>

<style scoped>
.filters {
  margin: 18px 0;
}
.browser {
  display: grid;
  grid-template-columns: minmax(320px, 38%) minmax(0, 1fr);
  align-items: stretch;
  gap: 24px;
}
.catalog,
.details {
  display: flex;
  flex-direction: column;
  gap: 16px;
  min-width: 0;
}
.list,
.body {
  overflow: auto;
  max-height: 55dvh;
  flex: 1 1 auto;
}
section + section {
  margin-top: 16px;
}
ul {
  list-style: none;
  padding: 0;
  margin: 6px 0;
}
li[data-value] {
  display: flex;
  align-items: center;
  gap: 8px;
  border-radius: 9px;
  border: 1px solid transparent;
  padding: 0 8px;
}
li.chosen {
  background: #eff9f4;
  border-color: #8dcbae;
}
.pack {
  display: grid;
  grid-template-columns: 44px minmax(0, 1fr);
  gap: 12px;
  text-align: left;
  align-items: center;
  width: 100%;
  min-width: 0;
  cursor: pointer;
  appearance: none;
  border: 0;
  background: none;
  color: inherit;
  font: inherit;
  padding: 10px 0;
  overflow-wrap: anywhere;
}
.pack:hover strong {
  color: #157450;
}
.art {
  position: relative;
  display: grid;
  place-content: center;
  background: #e2eee9;
  border-radius: 8px;
  width: 44px;
  height: 44px;
  color: #4b7d67;
}
.art img {
  width: 44px;
  height: 44px;
  object-fit: contain;
  image-rendering: pixelated;
}
.art i {
  position: absolute;
  right: -2px;
  top: -2px;
  width: 10px;
  height: 10px;
  background: #dd4444;
  border-radius: 50%;
  border: 2px solid white;
}
@media (prefers-reduced-motion: no-preference) {
  .art i {
    animation: pulse 1.5s infinite alternate;
  }
  @keyframes pulse {
    to {
      box-shadow: 0 0 0 4px #dd44442e;
    }
  }
}
.pack .detail {
  display: block;
}
.summary {
  display: -webkit-box;
  -webkit-box-orient: vertical;
  -webkit-line-clamp: 2;
  overflow: hidden;
  color: #456257;
  font-size: 13px;
}
.details {
  padding: 18px;
  border-radius: 12px;
  background: #f7f9f8;
  overflow-wrap: anywhere;
}
.details p,
footer > .row + .detail {
  margin: 8px 0;
}
footer {
  margin-top: auto;
  padding-top: 14px;
  border-top: 1px solid #dee7e2;
}
.n-empty {
  padding: 32px 0;
}
code {
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}
@media (max-width: 1000px) {
  .browser {
    grid-template-columns: minmax(0, 1fr);
  }
  .list {
    max-height: 42dvh;
  }
}
</style>
