<script setup lang="ts">
import { t } from '../i18n'
import type { Identity } from './vault'
import Portrait from './Portrait.vue'
import SkinPreview from './SkinPreview.vue'
defineProps<{ id: Identity; current?: boolean }>()
defineEmits<{ select: [] }>()
</script>
<template>
  <div class="card" :data-current="current">
    <SkinPreview :profile="id.profile" />
    <div class="details">
      <component
        :is="$slots.default ? 'button' : 'div'"
        :class="{ 'world-row': $slots.default }"
        class="summary"
        :aria-pressed="$slots.default ? current : undefined"
        @click="$emit('select')"
      >
        <Portrait :data="id.profile.avatar" :label="t('identity.avatar')" />
        <span class="name">
          <strong>{{ id.profile.name }}</strong>
          <small>{{ id.fingerprint }}</small>
        </span>
        <span class="model-name">{{ t(`identity.${id.profile.model}`) }}</span>
        <span v-if="$slots.default" class="status">{{
          t(current ? 'identity.current' : 'identity.use')
        }}</span>
      </component>
      <slot>
        <small v-if="id.gpg" class="fingerprint">{{
          t('identity.gpg', { fingerprint: id.gpg.fingerprint })
        }}</small>
      </slot>
    </div>
  </div>
</template>
<style scoped>
.card {
  display: grid;
  grid-template-columns: 100px 1fr;
  gap: 16px;
  align-items: center;
  text-align: left;
  overflow-wrap: anywhere;
}
.card .skin-preview {
  height: 148px;
}
.details,
.name {
  min-width: 0;
}
.card .summary {
  display: flex;
  width: 100%;
  align-items: center;
  padding: 4px;
  color: white;
  text-align: left;
  gap: 12px;
  background: none;
  border: 0;
  box-shadow: none;
}
.card button.summary:is(:hover, :focus-visible) {
  background: #ffffff19;
  outline: 2px solid white;
}
.summary canvas {
  width: 46px;
  height: 46px;
}
.name {
  flex: 1;
}
.name strong {
  font-size: 1.08em;
}
.card small {
  font-family: monospace;
  color: #ccc;
}
.status,
.model-name {
  font-size: 0.92em;
  color: #ddd;
}
[data-current='true'] .status {
  color: #ffff87;
}
.fingerprint {
  padding: 4px;
}
@media (max-width: 580px) {
  .card {
    grid-template-columns: 70px 1fr;
    gap: 6px;
  }
  .card .skin-preview {
    --zoom: 0.82;
    height: 122px;
  }
  .card .summary {
    gap: 6px;
    flex-wrap: wrap;
  }
  .summary canvas {
    height: 32px;
    width: 32px;
  }
  .model-name {
    display: none;
  }
  .name {
    min-width: 100px;
  }
}
</style>
