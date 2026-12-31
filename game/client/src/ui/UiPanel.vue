<script setup lang="ts">
import { computed } from 'vue'
import type { Panel } from './registry'
const props = defineProps<{ panel: Panel }>()
// Layout roles are host-owned, never arbitrary class names from a package.
// TODO(CV-06): Derive layout and button roles from host grants instead of official panel IDs.
const role = computed(() => {
  switch (props.panel.replace ?? props.panel.id) {
    case 'craftverse:backpack':
      return 'backpack'
    case 'craftverse:chest':
      return 'chest'
    case 'craftverse:grid':
      return 'grid'
    case 'craftverse:kiln':
      return 'kiln'
    default:
      return 'extension'
  }
})
const title = computed(() => props.panel.title())
</script>
<template>
  <section class="ui-panel" :class="role" :data-panel="panel.id" :aria-label="title">
    <h3>{{ title }}</h3>
    <template v-for="(child, i) in panel.children" :key="i">
      <small v-if="child.type === 'text'">{{ child.label() }}</small>
      <slot v-else-if="child.type === 'slots'" :group="child.group" :columns="child.columns" />
      <div v-else-if="child.type === 'progress'" class="meter">
        <small>{{ child.label() }}</small>
        <progress
          :value="child.value()"
          max="100"
          :aria-label="panel.target === 'hud' ? child.label() : title"
        ></progress>
      </div>
      <button
        v-else-if="child.type === 'button'"
        type="button"
        :class="
          panel.id.startsWith('craftverse:') ? [child.name, { quiet: !!child.expanded }] : 'quiet'
        "
        :disabled="!child.enabled()"
        :aria-expanded="child.expanded?.()"
        @click="child.press()"
      >
        {{ child.label() }}
      </button>
      <svg
        v-else-if="child.type === 'icon'"
        width="24"
        height="24"
        viewBox="0 0 8 8"
        aria-hidden="true"
      >
        <template v-for="(pixel, n) in child.pixels" :key="n">
          <rect
            v-if="pixel === '1'"
            :x="n % 8"
            :y="Math.floor(n / 8)"
            width="1"
            height="1"
            fill="currentColor"
          />
        </template>
      </svg>
    </template>
  </section>
</template>
<style scoped>
.ui-panel {
  min-width: 0;
  overflow-wrap: anywhere;
}
h3 {
  color: var(--cv-accent, #ffda87);
  font-size: 15px;
  margin: 10px 0 6px;
}
small {
  display: block;
  color: #c3d7e2;
  line-height: 1.6;
}
small:empty {
  display: none;
}
.ui-panel button {
  margin: 0;
  padding: 8px;
  font-size: 14px;
}
.ui-panel button:not(.quiet, :hover, :focus-visible) {
  background: var(--cv-accent, #ffda87);
}
.ui-panel .recipes {
  width: 100%;
  margin-bottom: 8px;
}
.grid small {
  margin-bottom: 6px;
}
.ui-panel .craft {
  width: 100%;
  margin: 10px 0;
}
.kiln {
  display: grid;
  grid-template-columns: 2fr 158px 1fr 1fr;
  grid-template-rows: auto auto;
  align-items: center;
  column-gap: 18px;
  border-top: 1px solid #39526b;
  padding: 12px 0 2px;
}
.kiln h3 {
  margin-top: 0;
  align-self: end;
}
.kiln > small {
  grid-column: 1;
  grid-row: 2;
  align-self: start;
}
.kiln > :not(h3, small) {
  grid-row: 1/3;
}
progress {
  width: 100%;
  accent-color: var(--cv-accent, #ffda87);
}
.extension {
  background: var(--cv-surface, #102336ed);
  border-radius: var(--cv-radius, 0);
  padding: 10px 14px;
  max-height: 28vh;
  overflow: auto;
}
.extension h3 {
  margin: 0 0 6px;
}
.extension svg {
  float: left;
  margin-right: 10px;
  color: var(--cv-accent, #ffda87);
}
.extension button {
  margin-top: 8px;
}
@media (max-width: 860px) {
  .kiln {
    grid-template-columns: 1fr 1fr;
    row-gap: 6px;
  }
  .kiln > .meter,
  .kiln > button {
    grid-row: 3;
  }
}
</style>
