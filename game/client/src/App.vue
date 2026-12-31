<script setup lang="ts">
import UiPanel from './ui/UiPanel.vue'
import { createUi } from './ui/host'
import { useOffline } from './offline'
import { t, msg } from './i18n'
import { computed, ref, shallowRef, onMounted, onUnmounted, defineAsyncComponent } from 'vue'
import IdentityPanel from './identity/IdentityPanel.vue'
import { loadIdentities, type Identity } from './identity/vault'
import WorldSession from './WorldSession.vue'
import type { World } from './worlds'
import { useGamepad } from './gamepad'
import { preferences } from './settings'
import SettingsPanel from './SettingsPanel.vue'
import WorldMenu from './WorldMenu.vue'
import SceneCanvas from './SceneCanvas.vue'
import type { ActionInput } from './input'

import { useBoot } from './boot'
import { probe } from './probe'
const world = shallowRef<World>()
const session = shallowRef<InstanceType<typeof WorldSession>>()
const { waiting, switching, apply, blocked } = useOffline(async () =>
  session.value ? session.value.leave() : true,
)
const settings = ref(preferences())
function updateSettings(next: typeof settings.value) {
  Object.assign(settings.value, next)
}
const ui = computed(() => createUi(settings.value.trail, null))
const editing = ref(false)
const managing = ref(false)
const active = shallowRef<Identity>()
onMounted(async () => {
  try {
    active.value ??= (await loadIdentities()).active
  } catch {
    /* The identity panel provides recovery. */
  }
})
const usingPad = useGamepad(settings)
const { state, detail, start } = useBoot(probe)
void start()
const version = __BUILD__
const commit = computed(() => {
  const sha = __SHA__ === 'unknown' ? t('app.unknown') : __SHA__
  return __DIRTY__ ? t('app.dirty', { commit: sha }) : sha
})
const panel = ref<HTMLDialogElement>()
const Diagnostics = defineAsyncComponent(() => import('./Diagnostics.vue'))
async function recoverChunk(event: Event) {
  event.preventDefault()
  if (world.value || waiting.value) return
  const key = 'cv-reloaded:' + __SHA__ + version
  try {
    const response = await fetch(import.meta.env.BASE_URL + 'version.json', { cache: 'no-store' })
    const latest = await response.json()
    if (
      response.ok &&
      (latest.version !== version || latest.sha !== __SHA__) &&
      !sessionStorage.getItem(key)
    ) {
      sessionStorage.setItem(key, '1')
      location.reload()
      return
    }
  } catch {
    /* Keep the running page usable offline. */
  }
  detail.value = msg('errors.resource')
  state.value = 'failed'
}
const TerrainLab = defineAsyncComponent(() => import('./TerrainLab.vue'))
const GpuLab = defineAsyncComponent(() => import('./GpuLab.vue'))
const MaterialLab = defineAsyncComponent(() => import('./MaterialLab.vue'))
const LightingLab = defineAsyncComponent(() => import('./LightingLab.vue'))
const BenchmarkLab = defineAsyncComponent(() => import('./BenchmarkLab.vue'))
const benchmark = ref(false)
const lighting = ref(false)
const gpu = ref(false)
const terrain = ref(false)
const materials = ref(false)
const inspecting = ref(false)
const panelActive = computed(
  () =>
    benchmark.value ||
    inspecting.value ||
    terrain.value ||
    gpu.value ||
    materials.value ||
    lighting.value,
)
async function syncPanel() {
  if (world.value && location.hash.startsWith('#/') && location.hash !== '#/') {
    if (!(await session.value?.leave())) {
      history.replaceState(null, '', '#/')
      return
    }
  }
  benchmark.value = location.hash === '#/benchmark'
  inspecting.value = location.hash === '#/diagnostics'
  terrain.value = location.hash === '#/terrain'
  lighting.value = location.hash === '#/lighting'
  gpu.value = location.hash === '#/gpu'
  materials.value = location.hash === '#/materials'
  if (panelActive.value) {
    if (!panel.value?.open) panel.value?.showModal()
  } else if (panel.value?.open) panel.value.close()
}
onMounted(() => {
  window.addEventListener('vite:preloadError', recoverChunk)
  syncPanel()
  window.addEventListener('hashchange', syncPanel)
})
onUnmounted(() => {
  window.removeEventListener('vite:preloadError', recoverChunk)
  window.removeEventListener('hashchange', syncPanel)
})
function dispatch({ action }: ActionInput) {
  if (action === 'retry') void start()
  if (action === 'inspect') location.hash = '/diagnostics'
  if (action === 'back') location.hash = '/'
}
function activate(event: MouseEvent, action: ActionInput['action']) {
  dispatch({ source: event.detail ? 'mouse' : 'keyboard', action })
}
</script>
<template>
  <div
    class="client"
    :class="{ reduced: settings.reduce }"
    :style="{ '--scale': settings.scale / 100 }"
  >
    <aside v-if="waiting" class="update" aria-live="polite">
      <small v-if="blocked">{{ t('app.busy') }}</small>
      <button :disabled="switching" @click="apply">
        {{ t(world ? 'app.saveUpdate' : 'app.update') }}
      </button>
    </aside>
    <WorldSession
      ref="session"
      v-if="world"
      :settings="settings"
      :using-pad="usingPad"
      :world="world"
      @settings="updateSettings"
      @leave="world = undefined"
    />
    <SceneCanvas v-if="!world" />
    <main v-if="!world" :inert="panelActive || switching">
      <section>
        <IdentityPanel v-if="managing" @selected="active = $event" @close="managing = false" />
        <SettingsPanel
          v-else-if="editing"
          :settings="settings"
          @save="settings = $event"
          @close="editing = false"
        />
        <WorldMenu v-else @enter="world = $event" :ready="state === 'ready' && !panelActive">
          <template #options>
            <button class="quiet" @click="managing = true">
              {{
                active
                  ? t('identity.current', {
                      name: active.profile.name,
                      code: active.fingerprint.slice(0, 6),
                    })
                  : t('identity.title')
              }}
            </button>
            <button class="quiet" @click="editing = true">
              {{ t('settings.title') }}
            </button>
          </template>
          <template #default>
            <p v-if="ui.problem" role="alert">{{ t(ui.problem) }}</p>
            <UiPanel
              v-for="item in ui.registry.list('menu')"
              :key="item.id"
              :panel="item"
            /> </template
        ></WorldMenu>
      </section>
      <footer :title="commit" aria-live="polite" :data-state="state">
        <div class="hint">
          {{
            t(
              usingPad
                ? settings.confirm
                  ? 'settings.padEast'
                  : 'settings.pad'
                : 'settings.desktop',
            )
          }}
        </div>
        {{ version === 'local-dev' ? t('app.development') : version }} · {{ t(`app.${state}`) }}
        <template v-if="state === 'failed'"
          >{{ detail && t(detail) }}
          <button @click="activate($event, 'retry')">{{ t('app.retry') }}</button></template
        >
        <button class="quiet check" @click="activate($event, 'inspect')">
          {{ t('app.diagnostics') }}
        </button>
      </footer>
    </main>
    <dialog
      :class="{ terrain: benchmark || terrain || gpu || materials || lighting }"
      ref="panel"
      @cancel.prevent="dispatch({ source: 'keyboard', action: 'back' })"
    >
      <BenchmarkLab v-if="benchmark" />
      <TerrainLab v-else-if="terrain" />
      <LightingLab v-else-if="lighting" />
      <GpuLab v-else-if="gpu" />
      <MaterialLab v-else-if="materials" />
      <h2 v-else>{{ t('app.diagnostics') }}</h2>
      <Diagnostics v-if="inspecting" :build="detail ? t(detail) : ''" />
      <nav v-if="inspecting">
        <a href="#/benchmark">{{ t('benchmark.title') }} →</a>
        <a href="#/terrain">{{ t('terrain.title') }} →</a>
        <a href="#/gpu">{{ t('gpu.title') }} →</a>
        <a href="#/materials">{{ t('material.title') }} →</a>
        <a href="#/lighting">{{ t('lighting.title') }} →</a>
      </nav>
      <button @click="activate($event, 'back')">{{ t('app.back') }}</button>
    </dialog>
  </div>
</template>
<style>
.update {
  position: fixed;
  z-index: 4;
  top: 12px;
  right: 12px;
  padding: 10px;
  background: #102336;
  max-width: 40vw;
}
.update small {
  display: block;
  margin-bottom: 8px;
}
:root {
  font-family: 'Trebuchet MS', 'PingFang SC', system-ui, sans-serif;
  color: white;
  --stone: url('./granite.png');
}
canvas {
  position: fixed;
  inset: 0;
  width: 100%;
  height: 100%;
}
.client {
  --slot: min(calc(44px * var(--scale)), 10vw);
}
.client.reduced * {
  animation: none !important;
  transition: none !important;
  scroll-behavior: auto !important;
}
main > section,
.session,
.extra-hud,
.firing {
  zoom: var(--scale);
}
main > section:has(.config) {
  width: min(calc(94vw / var(--scale)), 820px);
}
@media (max-width: 960px) {
  main > section,
  .session {
    zoom: min(1, var(--scale));
  }
}
main {
  position: relative;
  min-height: 100dvh;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  background: linear-gradient(#0d153210 25%, #12132047 52%, #0b14252b 80%, #080f1ccd);
  text-shadow: 2px 2px #141425;
}
main:not(:has(.home)) {
  background: #0b0e18ad;
  backdrop-filter: blur(5px);
}
main > section {
  margin: auto;
  width: min(94%, 620px);
  padding: 4vh 0;
}
main > section:has(.home) {
  width: 100%;
  padding-top: 9vh;
}
footer {
  font: bold 14px/1.5 monospace;
  padding: 12px 20px;
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
.hint {
  order: 1;
  margin-left: auto;
}
.check {
  order: 2;
}
.actions {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  align-items: center;
}
.actions button {
  flex: 1 1 auto;
}
button {
  cursor: pointer;
  border: 2px solid #171620;
  color: white;
  line-height: 1.25;
  font-family: inherit;
  font-size: 16px;
  font-weight: 600;
  padding: 10px 16px 12px;
  text-shadow: 2px 2px #262530;
  background:
    linear-gradient(#fff1, #11132035),
    var(--stone) 0 0/96px 96px,
    #73737d;
  image-rendering: pixelated;
  box-shadow:
    inset 3px 3px #fffeff66,
    inset -3px -4px #17122580,
    0 2px #070b1d66;
}
button:hover:enabled,
button:focus-visible {
  color: #fffec1;
  background:
    linear-gradient(#8797deba, #525d97bf),
    var(--stone) 0 0/96px 96px;
  border-color: white;
}
button:active:enabled {
  box-shadow: inset 3px 4px #17122580;
}
button:disabled {
  opacity: 0.6;
  cursor: default;
}
:focus-visible {
  outline: 3px solid #ffdc66;
  outline-offset: 2px;
}
a {
  color: #ffdf92;
}
@media (max-width: 640px) {
  footer {
    font-size: 12px;
    justify-content: center;
  }
  .hint {
    margin: 0;
  }
}
dialog {
  background: #182737;
  color: inherit;
  border: 1px solid #f2e6cc55;
  padding: 32px;
  width: min(400px, 72vw);
}
dialog nav {
  display: flex;
  flex-wrap: wrap;
  justify-content: space-between;
  gap: 8px;
  margin-bottom: 12px;
}
dialog a {
  color: #ffda87;
  padding: 12px 0;
}
dialog.terrain {
  width: min(960px, 86vw);
  padding: clamp(14px, 3vw, 32px);
}
dialog:has(> .expanded) > :not(.expanded) {
  display: none;
}
dialog::backdrop {
  background: #0a1122a6;
}
h2 {
  margin-top: 0;
}
html[data-local-pack] {
  --pack-icon-display: block;
  --pack-shape-display: none;
}
html[data-local-pack] .client :is(.shelf, .session.overlay, .inventory) button:not(.cell) {
  background: transparent;
  border-image: var(--pack-button) 3 fill / 6px;
  box-shadow: none;
  color: white;
}
html[data-local-pack]
  .client
  :is(.shelf, .session.overlay, .inventory)
  button:not(.cell):is(:hover, :focus-visible) {
  border-image-source: var(--pack-hover);
}
html[data-local-pack] .client :is(.shelf, .session.overlay, .inventory) button:not(.cell):disabled {
  border-image-source: var(--pack-disabled);
  opacity: 1;
  color: #aaa;
}
html[data-local-pack] .reticle {
  background: var(--pack-crosshair) center / contain no-repeat;
  width: 30px;
  height: 30px;
  image-rendering: pixelated;
  mix-blend-mode: difference;
  filter: none;
}
html[data-local-pack] .hotbar:not([data-theme]) {
  background: var(--pack-bar) center / 100% 100% no-repeat;
  image-rendering: pixelated;
  padding: calc(var(--slot) / 20);
  box-shadow: none;
}
html[data-local-pack] .hotbar:not([data-theme]) span {
  background: transparent;
  box-shadow: none;
  outline: none;
}
html[data-local-pack] .hotbar:not([data-theme]) span[aria-current='true']::before {
  content: '';
  position: absolute;
  left: -10%;
  top: -10%;
  width: 120%;
  height: 115%;
  background: var(--pack-selected) center / 100% 100% no-repeat;
}
html[data-local-pack] .session:not([data-theme]) .inventory .cell:not(.marked) {
  background: var(--pack-slot) center / 100% 100% no-repeat;
  image-rendering: pixelated;
  box-shadow: none;
}
html[data-local-pack]
  .session:not([data-theme])
  .inventory
  .cell:is(:hover, [aria-pressed='true']) {
  box-shadow: inset 0 0 0 3px white;
}
html[data-local-pack] :is(.inventory i, .carried i, .hotbar .cube)[style*='background-image'] {
  background-color: transparent;
  background-repeat: no-repeat;
  background-position: center;
  background-size: contain;
  clip-path: none;
}
html[data-local-pack] .hotbar .cube[style*='background-image']::before,
html[data-local-pack] .hotbar .cube[style*='background-image']::after {
  content: none;
}
</style>
