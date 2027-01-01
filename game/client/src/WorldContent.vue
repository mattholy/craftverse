<script setup lang="ts">
import { computed } from 'vue'
import builtinIcon from '../../builtin/trail/icon.png?inline'
import { i18n, t } from './i18n'
import {
  displayEntries,
  displayName,
  enabled,
  fieldSection,
  fields,
  info,
  manifest,
  values,
  type Entry,
  type Section,
} from './ui/packs'

const props = defineProps<{
  world: string
  entries?: Entry[]
  kind?: Section
}>()
const base = __DEFAULT_PACK__
const groups = computed(() =>
  (['mods', 'textures'] as const)
    .filter((kind) => !props.kind || kind === props.kind)
    .map((kind) => ({
      kind,
      title: t(kind === 'mods' ? 'settings.mods' : 'worldTransfer.resources'),
      items: displayEntries(props.entries ?? [], kind, props.world)
        .filter((entry) => enabled(entry, kind, props.world))
        .map((entry) => {
          const selected = values(entry, props.world)
          const options = fields(entry.files)
            .filter((field) => fieldSection(field) === kind)
            .map((field) => {
              const value = selected[field.key]
              return {
                key: field.key,
                label: field.label[i18n.global.locale.value],
                value:
                  typeof value === 'boolean'
                    ? t(value ? 'diagnostics.enabled' : 'diagnostics.disabled')
                    : value,
              }
            })
          const { id, version } = manifest(entry.files)
          const icon = info(entry.files)?.icon ?? builtinIcon
          return { id, version, icon, name: displayName(entry.files), options }
        }),
    })),
)
</script>

<template>
  <div
    class="world-content readonly-packs"
    role="region"
    :aria-label="t('pausedWorld.content')"
    tabindex="0"
    data-pad-scroll
  >
    <p v-if="!entries" role="alert">{{ t('packs.storage') }}</p>
    <template v-else>
      <div class="groups">
        <section
          v-for="group in groups"
          :key="group.kind"
          :data-kind="group.kind"
          :aria-label="group.title"
        >
          <h3>
            {{ group.title }}
            <small>{{ group.items.length + (group.kind === 'textures' ? 1 : 0) }}</small>
          </h3>
          <article v-for="item in group.items" :key="item.id" :data-package="item.id">
            <header>
              <img alt="" :src="item.icon" />
              <div>
                {{ item.name }}
                <small>{{ item.id }} · {{ item.version }}</small>
              </div>
            </header>
            <dl v-if="item.options.length">
              <template v-for="option in item.options" :key="option.key">
                <dt>{{ option.label }}</dt>
                <dd>{{ option.value }}</dd>
              </template>
            </dl>
          </article>
          <article v-if="group.kind === 'textures'" data-builtin>
            <header>
              <svg viewBox="0 0 32 32" aria-hidden="true">
                <path fill="#b1d885" d="M2 9 16 2l14 7-14 7z" />
                <path fill="#b4865e" d="M2 9l14 7v14L2 23z" />
                <path fill="#875e45" d="m16 16 14-7v14l-14 7z" />
                <path fill="#7ab351" d="M2 9l14 7v5L2 14z" />
                <path fill="#58863b" d="m16 16 14-7v5l-14 7z" />
              </svg>
              <div>
                {{ t('packs.defaultName', { name: base.name }) }}
                <small>{{ t('packs.always') }}</small>
              </div>
            </header>
          </article>
          <small v-else-if="!group.items.length" class="empty">{{ t('worldTransfer.none') }}</small>
        </section>
      </div>
      <small class="hint">
        <svg viewBox="0 0 16 16" aria-hidden="true">
          <path
            fill="currentColor"
            fill-rule="evenodd"
            d="M4 7V3h2V1h4v2h2v4h2v8H2V7zm2 0h4V3H6zm1 3v3h2v-3z"
          />
        </svg>
        {{ t('pausedWorld.readOnly') }}
      </small>
    </template>
  </div>
</template>
<style scoped>
.readonly-packs {
  width: min(100%, 38em);
  margin-inline: auto;
  overflow-wrap: anywhere;
  text-align: left;
  scroll-margin-block: 0.5em;
}
.groups {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(min(100%, 15em), 1fr));
  gap: 0.85em;
}
section {
  display: flex;
  flex-direction: column;
  gap: 0.4em;
}
h3 {
  display: flex;
  align-items: baseline;
  justify-content: space-between;
  gap: 0.5em;
  font: inherit;
  color: #ffe297;
  margin: 0;
  padding-bottom: 0.15em;
  border-bottom: 2px solid #ffffff38;
}
article {
  padding: 0.55em 0.65em;
  background: #0b0b1280;
  box-shadow:
    inset 0 1px #ffffff14,
    0 2px #0004;
}
header {
  display: flex;
  align-items: center;
  gap: 0.55em;
  line-height: 1.35;
}
header :is(img, svg) {
  flex: none;
  width: 2.35em;
  height: 2.35em;
  object-fit: contain;
  image-rendering: pixelated;
}
small,
dt {
  display: block;
  color: #c2cedc;
}
.empty {
  margin: 0.5em 0;
}
dl {
  display: grid;
  grid-template-columns: 1fr fit-content(48%);
  gap: 0.16em 0.65em;
  font-size: 0.88em;
  padding-top: 0.4em;
  margin: 0.45em 0 0;
  border-top: 1px solid #fff3;
}
dd {
  text-align: right;
  margin: 0;
}
.hint {
  display: flex;
  align-items: flex-start;
  gap: 0.45em;
  margin-top: 1em;
  line-height: 1.45;
}
.hint svg {
  flex: none;
  width: 1em;
  height: 1em;
  margin-top: 0.2em;
}
</style>
