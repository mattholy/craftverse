<script setup lang="ts">
import { computed } from 'vue'
import { i18n, t } from './i18n'
import {
  displayEntries,
  displayName,
  enabled,
  fieldSection,
  fields,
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
      items: displayEntries(props.entries ?? [], kind)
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
          return { id, version, name: displayName(entry.files), options }
        }),
    })),
)
</script>

<template>
  <div class="world-content readonly-packs">
    <p v-if="!entries" role="alert">{{ t('packs.storage') }}</p>
    <template v-else>
      <small>{{ t('worldEditor.readOnly') }}</small>
      <section
        v-for="group in groups"
        :key="group.kind"
        :data-kind="group.kind"
        :aria-label="t(`settings.${group.kind}`)"
      >
        <h3 v-if="!kind">{{ t(`settings.${group.kind}`) }}</h3>
        <article v-for="item in group.items" :key="item.id" :data-package="item.id">
          <header>
            <span>{{ item.name }}</span
            ><small>{{ item.version }}</small>
          </header>
          <small>{{ item.id }}</small>
          <dl v-if="item.options.length">
            <template v-for="option in item.options" :key="option.key">
              <dt>{{ option.label }}</dt>
              <dd>{{ option.value }}</dd>
            </template>
          </dl>
        </article>
        <article v-if="group.kind === 'textures'">
          <header>
            <span>{{ t('packs.defaultName', { name: base.name }) }}</span>
            <small>{{ t('packs.always') }}</small>
          </header>
        </article>
        <small v-else-if="!group.items.length">{{ t('worldEditor.none') }}</small>
      </section>
    </template>
  </div>
</template>
<style scoped>
.readonly-packs {
  width: min(100%, 36em);
  margin-inline: auto;
  overflow-wrap: anywhere;
  text-align: left;
}
h3 {
  font: inherit;
  color: #ffe297;
  margin: 0.75em 0 0.25em;
}
article {
  padding: 0.55em 0.75em;
  margin-block: 0.35em;
  background: #0004;
  border-block: 1px solid #fff3;
}
header {
  display: flex;
  justify-content: space-between;
  align-items: baseline;
  gap: 1em;
}
small,
dt {
  color: #c2cedc;
}
dl {
  display: grid;
  grid-template-columns: 1fr auto;
  gap: 0.2em 1em;
  padding-top: 0.5em;
  margin: 0.4em 0 0;
  border-top: 1px solid #fff3;
}
dd {
  text-align: right;
  margin: 0;
}
</style>
