<script setup lang="ts">
import { ref } from 'vue'
import { t } from '../i18n'
import LastCharacter from '../identity/LastCharacter.vue'
import type { Character } from '../identity/visits'
import ServerForm from './ServerForm.vue'

defineProps<{ characters: Character[]; active: Character }>()
const emit = defineEmits<{ close: [] }>()
const vFocus = { mounted: (el: HTMLElement) => el.focus() }
const server = ref(true)
const busy = ref(false)
const waiting = ref(false)
const visits = ref(0)
</script>

<template>
  <div class="shelf browser-menu" tabindex="-1" v-focus @keydown.esc="emit('close')">
    <h2>{{ t(waiting ? 'online.waitTitle' : 'menu.multi') }}</h2>
    <div v-if="!waiting" class="choices">
      <button :aria-pressed="server" :disabled="busy" @click="server = true">
        {{ t('online.server') }}
      </button>
      <button :aria-pressed="!server" :disabled="busy" @click="server = false">
        {{ t('online.room') }}
      </button>
    </div>
    <div class="entries">
      <p class="current-character">
        {{ t('menu.activeCharacter', { name: active.name, code: active.fingerprint }) }}
      </p>
      <LastCharacter
        v-if="!waiting"
        :key="`visit-${visits}`"
        destination="multiplayer"
        :characters="characters"
        :active="active"
      />
      <p v-if="!waiting" class="ownership">
        {{ t(server ? 'online.serverOwner' : 'online.roomOwner') }}
      </p>
      <ServerForm
        :key="server ? 'server' : 'room'"
        :room="!server"
        :character="active"
        @busy="busy = $event"
        @waiting="waiting = $event"
        @joined="visits++"
      />
    </div>
    <div class="menu-buttons">
      <div>
        <button data-back @click="emit('close')">
          {{ t(waiting ? 'online.returnHome' : busy ? 'online.disconnectBack' : 'app.back') }}
        </button>
      </div>
    </div>
  </div>
</template>

<style scoped>
.choices {
  display: flex;
  width: min(94%, calc(260 * var(--unit)));
  gap: calc(4 * var(--unit));
  margin-bottom: calc(6 * var(--unit));
}
.choices button {
  flex: 1;
}
.choices [aria-pressed='true'] {
  color: #ffffa0;
  outline: 2px solid currentColor;
  outline-offset: -3px;
}
.ownership {
  color: #c6edf9;
  margin: 12px 0 0;
  line-height: 1.45;
}
.invitation label {
  display: grid;
  gap: 6px;
  margin-top: 16px;
}
input {
  padding: 8px;
  opacity: 0.5;
}
.menu-buttons {
  width: var(--menu-width);
}
</style>
