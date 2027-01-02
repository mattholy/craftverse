<script setup lang="ts">
import { onBeforeUnmount, onMounted, ref, useId } from 'vue'
import { t } from './i18n'

const props = defineProps<{
  title: string
  message?: string
  back?: string
  confirm?: string
  negative?: boolean
  busy?: boolean
  confirmDisabled?: boolean
  wide?: boolean
}>()
const emit = defineEmits<{ close: []; confirm: [] }>()
const dialog = ref<HTMLDialogElement>()
const id = useId()
function dismiss() {
  if (!props.busy) emit('close')
}
// Mounting opens a modal. Only the owner may finish an asynchronous confirmation.
onMounted(() => dialog.value?.showModal())
onBeforeUnmount(() => dialog.value?.close())
</script>
<template>
  <dialog
    ref="dialog"
    class="game-dialog"
    :class="{ wide }"
    :aria-label="title"
    :aria-describedby="message ? id : undefined"
    :aria-busy="busy"
    @keydown.stop
    @cancel.prevent="dismiss"
  >
    <h2 v-if="!wide">{{ title }}</h2>
    <div class="dialog-content">
      <p v-if="message" :id="id">{{ message }}</p>
      <slot />
    </div>
    <div class="dialog-actions">
      <button type="button" data-back autofocus :disabled="busy" @click="dismiss">
        {{ back ?? t(confirm ? 'menu.cancel' : 'app.back') }}
      </button>
      <button
        v-if="confirm"
        type="button"
        :class="{ negative }"
        :disabled="busy || confirmDisabled"
        @click="emit('confirm')"
      >
        {{ confirm }}
      </button>
    </div>
  </dialog>
</template>
<style>
.client > .game-dialog {
  zoom: var(--menu-scale);
}
.game-dialog {
  box-sizing: border-box;
  width: calc(268 * var(--unit));
  max-width: calc(94dvw / var(--menu-scale));
  max-height: calc(92dvh / var(--menu-scale));
  padding: 0;
  background:
    var(--pack-menu, none) 0 0/32px 32px,
    #26262cfa;
  border: 2px solid #0a090f;
  box-shadow:
    inset 2px 2px #ffffff40,
    inset -2px -2px #0008,
    0 4px #0006;
  color: white;
  font-size: calc(9 * var(--unit));
  line-height: 1.5;
  text-shadow: 2px 2px #13131c;
  overflow-wrap: anywhere;
  text-align: start;
}
.game-dialog[open] {
  display: flex;
  flex-direction: column;
}
.game-dialog::backdrop {
  background: #05050bb3;
  backdrop-filter: blur(2px);
}
dialog.game-dialog h2 {
  margin: calc(7 * var(--unit)) 0;
  text-align: center;
  font: inherit;
  color: #ffe297;
}
.game-dialog .dialog-content {
  overflow: auto;
  padding: calc(10 * var(--unit));
  background:
    var(--pack-header, linear-gradient(#fff3, #0008)) top/64px 4px repeat-x,
    var(--pack-footer, linear-gradient(#0008, #fff3)) bottom/64px 4px repeat-x,
    var(--pack-list, none) 0 0/32px 32px,
    #0005;
}
.game-dialog .dialog-content > p:only-child {
  text-align: center;
  margin: calc(3 * var(--unit)) 0;
  color: white;
}
.game-dialog .dialog-actions {
  padding: calc(7 * var(--unit));
  display: flex;
  gap: calc(5 * var(--unit));
  justify-content: center;
}
.game-dialog .dialog-actions button {
  font: inherit;
  line-height: 1.25;
  min-height: calc(20 * var(--unit));
  min-width: 0;
  max-width: var(--menu-width);
  padding: 4px 6px;
  flex: 1;
}
.game-dialog.wide {
  width: max(960px, calc(340 * var(--unit)));
}
.game-dialog:has(.expanded) .dialog-actions,
.game-dialog .dialog-content:has(> .expanded) > :not(.expanded) {
  display: none;
}
</style>
