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
    @leave="world = undefined"
  />
  <SceneCanvas v-if="!world" />
  <main v-if="!world" :inert="panelActive || switching">
    <header>
      <div><i></i> {{ t('menu.local') }}</div>
      <div class="actions">
        <button v-if="!editing && !managing" class="quiet" @click="managing = true">
          {{
            active
              ? t('identity.current', {
                  name: active.profile.name,
                  code: active.fingerprint.slice(0, 6),
                })
              : t('identity.title')
          }}
        </button>
        <button v-if="!editing && !managing" class="quiet" @click="editing = true">
          {{ t('settings.title') }}
        </button>
        <button class="quiet" @click="activate($event, 'inspect')">
          {{ t('app.diagnostics') }} →
        </button>
      </div>
    </header>
    <section>
      <h1 v-if="!editing && !managing">{{ t('app.name') }}</h1>
      <IdentityPanel v-if="managing" @selected="active = $event" @close="managing = false" />
      <SettingsPanel
        v-else-if="editing"
        :settings="settings"
        @save="settings = $event"
        @close="editing = false"
      />
      <WorldMenu v-else @enter="world = $event" :ready="state === 'ready' && !panelActive">
        <p v-if="ui.problem" role="alert">{{ t(ui.problem) }}</p>
        <UiPanel v-for="item in ui.registry.list('menu')" :key="item.id" :panel="item" />
      </WorldMenu>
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
  font-family: system-ui, sans-serif;
  color: #fff9e7;
}
canvas {
  position: fixed;
  inset: 0;
  width: 100%;
  height: 100%;
}
main {
  position: relative;
  min-height: 100dvh;
  box-sizing: border-box;
  display: flex;
  flex-direction: column;
  justify-content: space-between;
  padding: 5vh 7vw;
  gap: 24px;
  background: linear-gradient(90deg, #101b32ba, transparent 76%);
}
header,
.actions {
  display: flex;
  align-items: center;
  gap: 12px;
  flex-wrap: wrap;
}
header {
  justify-content: space-between;
}
.actions a {
  color: #ffda87;
}
button.quiet {
  background: #23374d;
  color: #fff9e7;
  box-shadow: 0 4px #0a1a2b;
  padding: 10px 16px;
}
button.quiet:hover,
button.quiet:focus-visible {
  background: #34506c;
}
button:focus-visible,
a:focus-visible {
  outline: 3px solid white;
  outline-offset: 3px;
}
button:disabled {
  opacity: 0.55;
  cursor: default;
}
main section {
  width: min(480px, 100%);
}
.hint {
  margin-bottom: 10px;
  color: #ffda87;
}
header,
footer {
  font: bold 14px monospace;
  letter-spacing: 0.12em;
}
header i {
  display: inline-block;
  width: 12px;
  height: 12px;
  background: #ffcf77;
  box-shadow: 4px 4px #d87d59;
  margin-right: 12px;
}
h1 {
  font: 900 clamp(40px, 8.5vw, 108px)/1 system-ui;
  letter-spacing: -0.065em;
  margin: 0 0 28px;
  text-shadow: 0 6px #412e4655;
}
button {
  cursor: pointer;
  border: none;
  color: #242538;
  background: #ffda87;
  font: bold 16px system-ui;
  box-shadow: 0 5px #c57852;
  padding: 14px 24px;
}
button:hover,
button:focus-visible {
  background: #ffecbb;
}
main span {
  margin-left: 42px;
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
</style>
