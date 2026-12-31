<script setup lang="ts">
import { computed } from 'vue'
import { t } from '../i18n'
import { lastVisit, type Character } from './visits'

const props = defineProps<{
  destination: Parameters<typeof lastVisit>[0]
  characters: Character[]
  active: Character
}>()
const visit = computed(() => lastVisit(props.destination, props.characters))
</script>

<template>
  <small
    class="last-character"
    :class="{ different: visit && visit.character?.publicKey !== active.publicKey }"
  >
    {{
      t(destination === 'multiplayer' ? 'menu.lastOnline' : 'menu.lastCharacter', {
        character: visit?.character
          ? t('menu.character', { name: visit.character.name, code: visit.character.fingerprint })
          : visit
            ? t('menu.removedCharacter', { code: visit.fingerprint })
            : t('menu.noVisit'),
      })
    }}
  </small>
</template>
<style scoped>
small.last-character {
  display: block;
  color: #d3deeb;
  overflow-wrap: anywhere;
}
small.last-character.different {
  color: #ffe297;
}
</style>
