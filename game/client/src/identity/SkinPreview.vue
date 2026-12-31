<script setup lang="ts">
import { computed } from 'vue'
import InventoryPlayer from '../InventoryPlayer.vue'
import { t } from '../i18n'
import { pixels, preset, type Profile } from './art'
const props = defineProps<{ profile: Profile }>()
const texture = computed(() => {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 64
  const skin = props.profile.skin
  // Old built-in skins filled the entire clothing layer with navy. Keep signed data intact.
  const blue = skin === preset('skin', true, true)
  const source = blue || skin === preset('skin', false, true) ? preset('skin', blue) : skin
  canvas.getContext('2d')!.putImageData(pixels(source), 0, 0)
  return canvas.toDataURL()
})
</script>
<template>
  <InventoryPlayer :texture="texture" :model="profile.model" :label="t('identity.turn')" />
</template>
