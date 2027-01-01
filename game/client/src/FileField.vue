<script setup lang="ts">
import { ref } from 'vue'
import { t } from './i18n'
defineProps<{ accept: string; showName?: boolean }>()
const emit = defineEmits<{ change: [event: Event] }>()
const name = ref('')
function choose(event: Event) {
  name.value = (event.target as HTMLInputElement).files?.[0]?.name ?? ''
  emit('change', event)
}
</script>
<template>
  <span class="file-field" :title="showName === false ? undefined : name">
    <span aria-hidden="true">{{ (showName !== false && name) || t('app.chooseFile') }}</span>
    <input type="file" :accept="accept" @change="choose" />
  </span>
</template>
<style scoped>
.file-field {
  display: grid;
  position: relative;
  width: 57%;
  min-width: 0;
}
.file-field span {
  padding: 6px;
  overflow: hidden;
  white-space: nowrap;
  text-overflow: ellipsis;
  text-align: center;
  background:
    var(--stone) 0 0/96px 96px,
    #686870;
  border: 2px solid #171620;
  border-image: var(--pack-button, none) 3 fill / 6px;
  image-rendering: pixelated;
}
.file-field:hover span,
.file-field:focus-within span {
  border-color: white;
  border-image-source: var(--pack-hover, none);
}
:is(.shelf, .game-dialog) .file-field input[type='file'] {
  width: 100%;
  height: 100%;
  position: absolute;
  inset: 0;
  opacity: 0;
  cursor: pointer;
}
</style>
