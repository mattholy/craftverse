<script setup lang="ts">
import KeyGuide from './KeyGuide.vue'
import GameDialog from './GameDialog.vue'
import './menu-controls.css'
import { useOffline } from './offline'
import { t, msg } from './i18n'
import { computed, ref, shallowRef, onMounted, onUnmounted, defineAsyncComponent, watch } from 'vue'
import { providePackUpdates } from './ui/packUpdates'
import { libraryKey } from './ui/packs'
import IdentityPanel from './identity/IdentityPanel.vue'
import OnlineMenu from './multiplayer/OnlineMenu.vue'
import { describe, type Character } from './identity/visits'
import { loadIdentities } from './identity/vault'
import WorldSession from './WorldSession.vue'
import type { World } from './worlds'
import { useGamepad } from './gamepad'
import { preferences } from './settings'
import SettingsPanel from './SettingsPanel.vue'
import { localClient } from './multiplayer/transport'
import WorldMenu from './WorldMenu.vue'
import TitleMark from './TitleMark.vue'
import SceneCanvas from './SceneCanvas.vue'
import type { ActionInput } from './input'

import { useBoot } from './boot'
import { probe } from './probe'
const multiplayer = localClient()
const world = shallowRef<{ save: World; character: Character }>()
const session = shallowRef<InstanceType<typeof WorldSession>>()
const { waiting, switching, apply, blocked } = useOffline(async () =>
  session.value ? session.value.leave() : true,
)
const settings = ref(preferences())
function updateSettings(next: typeof settings.value) {
  Object.assign(settings.value, next)
}
const screen = ref<'home' | 'settings' | 'identity' | 'single' | 'multi'>('home')
const category = ref<'access' | 'language'>()
function options(section?: typeof category.value) {
  category.value = section
  screen.value = 'settings'
}
function enter(next: World) {
  if (!active.value) return
  world.value = { save: next, character: active.value }
  screen.value = 'home'
}
const notice = ref<'menu.quit' | 'menu.friends'>()
const characters = shallowRef<Character[]>([])
const active = shallowRef<Character & { profile: import('./identity/art').Profile }>()
const loaded = ref(false)
let request = 0
async function refreshCharacters() {
  const id = ++request
  const result = await loadIdentities().catch(() => undefined)
  if (request !== id) return
  characters.value = result?.list.map(describe) ?? []
  active.value = result?.active && { ...describe(result.active), profile: result.active.profile }
  loaded.value = true
  if (!active.value && (screen.value === 'single' || screen.value === 'multi'))
    screen.value = 'home'
}
function home() {
  world.value = undefined
  screen.value = 'home'
  loaded.value = false
  active.value = undefined
  void refreshCharacters()
}
onMounted(() => {
  void refreshCharacters()
  window.addEventListener('focus', refreshCharacters)
})
onUnmounted(() => window.removeEventListener('focus', refreshCharacters))
const usingPad = useGamepad(settings)
const { state, detail, start } = useBoot(probe)
void start()
const version = __BUILD__
const bugReport =
  'https://github.com/mattholy/craftverse/issues/new?template=bug_report.yml&version=' +
  encodeURIComponent(version)
const commit = computed(() => {
  const sha = __SHA__ === 'unknown' ? t('app.unknown') : __SHA__
  return __DIRTY__ ? t('app.dirty', { commit: sha }) : sha
})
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
const packUpdates = providePackUpdates()
const updateCount = packUpdates.count
const atTitle = computed(() => screen.value === 'home' && !world.value && !panelActive.value)
function checkPacks() {
  if (atTitle.value) void packUpdates.refresh()
}
function libraryChanged(event: StorageEvent) {
  if (event.key === null || event.key === libraryKey) checkPacks()
}
watch(atTitle, checkPacks, { flush: 'post' })
async function syncPanel() {
  if (
    world.value &&
    location.hash.startsWith('#/') &&
    location.hash !== '#/' &&
    !(session.value?.configuring && location.hash === '#/diagnostics')
  ) {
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
}
onMounted(() => {
  window.addEventListener('vite:preloadError', recoverChunk)
  syncPanel()
  window.addEventListener('storage', libraryChanged)
  checkPacks()
  window.addEventListener('hashchange', syncPanel)
})
onUnmounted(() => {
  window.removeEventListener('storage', libraryChanged)
  packUpdates.stop()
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
    <aside v-if="world && waiting" class="update" aria-live="polite">
      <small v-if="blocked">{{ t('app.busy') }}</small>
      <button :disabled="switching" @click="apply">
        {{ t('app.saveUpdate') }}
      </button>
    </aside>
    <WorldSession
      ref="session"
      v-if="world"
      :settings="settings"
      :using-pad="usingPad"
      :world="world.save"
      :character="world.character"
      @settings="updateSettings"
      @inspect="activate($event, 'inspect')"
      @leave="home"
    />
    <SceneCanvas v-if="!world" />
    <main v-if="!world" :inert="switching">
      <section>
        <IdentityPanel v-if="screen === 'identity'" @close="home" />
        <SettingsPanel
          v-else-if="screen === 'settings'"
          :initial="category"
          :settings="settings"
          @change="updateSettings"
          @close="screen = 'home'"
          @inspect="activate($event, 'inspect')"
        />
        <WorldMenu
          v-else-if="screen === 'single' && active"
          :characters="characters"
          :active="active"
          @enter="enter"
          @close="screen = 'home'"
          :ready="state === 'ready' && !panelActive"
        />
        <OnlineMenu
          v-else-if="screen === 'multi' && active && multiplayer"
          :key="active.publicKey"
          :active="active"
          :characters="characters"
          @close="screen = 'home'"
        />
        <div v-else class="shelf home">
          <TitleMark />
          <div class="title-actions">
            <button v-if="waiting" class="positive" :disabled="switching" @click="apply">
              {{ t('app.update') }}
            </button>
            <small v-if="waiting && blocked" role="alert">{{ t('app.busy') }}</small>
            <button
              :disabled="!active"
              :title="!active ? t('menu.needCharacter') : undefined"
              @click="screen = 'single'"
            >
              {{ t('menu.local') }}
            </button>
            <button
              :disabled="!active || !multiplayer"
              :title="
                !multiplayer ? t('menu.unavailable') : !active ? t('menu.needCharacter') : undefined
              "
              @click="screen = 'multi'"
            >
              {{ t('menu.multi') }}
            </button>
            <button
              class="identity-link"
              :disabled="!loaded"
              :aria-label="
                characters.length ? t('identity.manage', { count: characters.length }) : undefined
              "
              @click="screen = 'identity'"
            >
              {{ t(characters.length ? 'identity.title' : 'identity.login') }}
              <span v-if="characters.length" aria-hidden="true">{{ characters.length }}</span>
            </button>
            <div class="shortcuts">
              <button
                :disabled="!multiplayer"
                :title="t('menu.friends')"
                :aria-label="t('menu.friends')"
                @click="notice = 'menu.friends'"
              >
                <i class="friends"></i><span>{{ t('menu.friends') }}</span>
              </button>
              <button
                v-for="k in ['language', 'access'] as const"
                :key="k"
                :title="t(`settings.${k}`)"
                :aria-label="t(`settings.${k}`)"
                @click="options(k)"
              >
                <i :class="k"></i><span>{{ t(`settings.${k}`) }}</span>
              </button>
            </div>
            <div class="last-row">
              <button
                class="options-link"
                @click="options()"
                :aria-describedby="updateCount ? 'pack-update-count' : undefined"
                :title="updateCount ? t('packs.updates', { count: updateCount }) : undefined"
              >
                {{ t('menu.options') }}
                <span v-if="updateCount" aria-hidden="true" class="update-count">{{
                  updateCount
                }}</span>
              </button>
              <span v-if="updateCount" id="pack-update-count" hidden>{{
                t('packs.updates', { count: updateCount })
              }}</span>
              <button @click="notice = 'menu.quit'">{{ t('menu.quit') }}</button>
            </div>
          </div>
        </div>
      </section>
      <footer :title="commit" aria-live="polite" :data-state="state">
        <a
          v-if="screen === 'home'"
          class="bug-report"
          :href="bugReport"
          target="_blank"
          rel="noopener noreferrer"
          :title="t('menu.bugHint')"
        >
          <svg aria-hidden="true" viewBox="0 0 16 16" fill="currentColor">
            <path
              fill-rule="evenodd"
              d="M4 1h2v2h4V1h2v2h-2v1h2v2h2V4h2v3h-4v1h3v2h-3v1h4v3h-2v-2h-2v1h-2v2H6v-2H4v-1H2v2H0v-3h4v-1H1V8h3V7H0V4h2v2h2V4h2V3H4zm2 5v1h4V6zm1 3v4h2V9z"
            />
          </svg>
          {{ t('menu.reportBug') }}
        </a>
        <KeyGuide
          v-if="screen === 'home' && settings.guide"
          class="hint"
          menu
          :settings="settings"
          :pad="usingPad"
        />
        {{ version === 'local-dev' ? t('app.development') : version }} · {{ t(`app.${state}`) }}
        <template v-if="state === 'failed'"
          >{{ detail && t(detail) }}
          <button @click="activate($event, 'retry')">{{ t('app.retry') }}</button></template
        >
      </footer>
    </main>
    <GameDialog
      v-if="notice"
      :title="t(notice)"
      :message="
        notice === 'menu.quit' ? t('menu.closeTab') : t('menu.pending', { name: t(notice) })
      "
      @close="notice = undefined"
    />
    <GameDialog
      v-if="panelActive"
      :wide="!inspecting"
      :title="
        t(
          benchmark
            ? 'benchmark.title'
            : terrain
              ? 'terrain.ridge'
              : lighting
                ? 'lighting.title'
                : gpu
                  ? 'gpu.title'
                  : materials
                    ? 'material.title'
                    : 'app.diagnostics',
        )
      "
      @close="dispatch({ source: 'keyboard', action: 'back' })"
    >
      <BenchmarkLab v-if="benchmark" />
      <TerrainLab v-else-if="terrain" />
      <LightingLab v-else-if="lighting" />
      <GpuLab v-else-if="gpu" />
      <MaterialLab v-else-if="materials" />
      <Diagnostics v-else :build="detail ? t(detail) : ''" />
    </GameDialog>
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
  --menu-scale: var(--scale);
  --unit: clamp(1.8px, 0.19dvh, 4px);
  --menu-width: min(94%, calc(200 * var(--unit)));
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
main > section:has(.config, .browser-menu, .home) {
  width: 100%;
  padding: 0;
  margin: 0;
}
main:has(.config, .browser-menu) footer[data-state='ready'] {
  display: none;
}
main:has(.home) > section {
  flex: 1;
  display: grid;
}
main:has(.home) {
  background: #0002;
}
main:has(.browser-menu, .config),
.session.overlay.configuring {
  background:
    var(--pack-menu, none) 0 0/32px 32px,
    #0007;
  backdrop-filter: blur(5px);
}
@media (max-width: 960px) {
  .client {
    --menu-scale: min(1, var(--scale));
  }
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
main:not(:has(.home, .browser-menu, .config)) {
  background: #0b0e18ad;
  backdrop-filter: blur(5px);
}
main > section {
  margin: auto;
  width: min(94%, 620px);
  padding: 4vh 0;
}

footer {
  position: relative;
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

.actions {
  display: flex;
  gap: 10px;
  flex-wrap: wrap;
  align-items: center;
}
.actions button {
  flex: 1 1 auto;
}
button,
.bug-report,
:where(.config) label:not(.slider) {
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
footer .bug-report {
  position: absolute;
  bottom: 100%;
  left: 20px;
  display: inline-flex;
  gap: 0.55em;
  align-items: center;
  font:
    600 15px/1.25 system-ui,
    sans-serif;
  text-decoration: none;
  padding: 8px 14px 10px;
}
.bug-report svg {
  width: 1em;
  height: 1em;
}
@media (max-width: 640px), (max-height: 540px) {
  footer .bug-report {
    position: static;
    font-size: 12px;
  }
}
.bug-report:is(:hover, :focus-visible),
button:hover:enabled,
button:focus-visible,
:where(.config) label:not(.slider):is(:hover, :has(:focus-visible)) {
  color: #fffec1;
  background:
    linear-gradient(#8797deba, #525d97bf),
    var(--stone) 0 0/96px 96px;
  border-color: white;
}
button:active:enabled,
:where(.config) label:not(.slider):active {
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
h2 {
  margin-top: 0;
}
.shelf.home,
.shelf.browser-menu,
.shelf.config {
  background: none;
  padding: 0;
  box-shadow: none;
  border: 0;
  text-align: center;
}
:is(.home, .browser-menu, .config) button {
  font-size: calc(9 * var(--unit));
  font-weight: 400;
  min-height: calc(20 * var(--unit));
  padding: 4px 6px;
  min-width: 0;
}
.home {
  position: relative;
}
.title-actions {
  width: var(--menu-width);
  margin: 0 auto 16px;
  display: grid;
  gap: calc(4 * var(--unit));
}
.title-actions:has(> .positive) {
  margin-top: calc(-24 * var(--unit));
}
.identity-link {
  display: grid;
  grid-template-columns: 1fr auto 1fr;
  align-items: center;
}
.identity-link::before {
  content: '';
}
.identity-link span {
  justify-self: end;
  padding: 0 0.5em;
  color: #ffdf87;
  font: bold 0.95em monospace;
}
.shortcuts,
.last-row {
  display: flex;
  justify-content: center;
  gap: calc(4 * var(--unit));
}
.last-row button {
  flex: 1;
}
.last-row .options-link {
  position: relative;
  overflow: visible;
}
.update-count {
  position: absolute;
  top: 0;
  right: 0;
  transform: translate(25%, -35%);
  z-index: 1;
  pointer-events: none;
  min-width: 1.55em;
  padding-inline: 0.3em;
  box-sizing: border-box;
  font: bold 0.8em/1.55 monospace;
  text-align: center;
  text-shadow: 0 1px #570c0a;
  color: white;
  background: #ce2e2a;
  border-radius: 1em;
  box-shadow:
    0 0 0 2px #2a1419,
    inset 0 2px #ff6756;
}
.shortcuts button {
  flex: 1;
}
html[data-local-pack] .shortcuts button {
  padding: 0;
  flex: none;
  width: calc(20 * var(--unit));
}
html[data-local-pack] .shortcuts span {
  display: none;
}
.shortcuts i {
  display: none;
}
html[data-local-pack] .shortcuts i {
  display: block;
  width: calc(15 * var(--unit));
  height: calc(15 * var(--unit));
  margin: auto;
  background-size: contain;
  background-position: center;
  background-repeat: no-repeat;
}
.friends {
  background-image: var(--pack-friends);
}
.language {
  background-image: var(--pack-language);
}
.access {
  background-image: var(--pack-access);
}
html[data-local-pack] {
  --pack-icon-display: block;
  --pack-shape-display: none;
}
html[data-local-pack]
  .client
  :is(.shelf, .session.overlay, .inventory, dialog)
  :is(button:not(.cell, .world-row, .pack-row), :where(.config) label:not(.slider)) {
  background: transparent;
  border-image: var(--pack-button) 3 fill / 6px;
  box-shadow: none;
  color: white;
}
html[data-local-pack]
  .client
  :is(.shelf, .session.overlay, .inventory, dialog)
  :is(button:not(.cell, .world-row, .pack-row), :where(.config) label:not(.slider)):is(
    :hover,
    :focus-visible,
    :has(:focus-visible)
  ) {
  border-image-source: var(--pack-hover);
}
html[data-local-pack]
  .client
  :is(.shelf, .session.overlay, .inventory, dialog)
  button:not(.cell, .world-row, .pack-row):disabled {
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
html[data-local-pack]
  .session:not([data-theme])
  .inventory:not(.creative-browser, .survival-sheet)
  .cell:not(.marked) {
  background: var(--pack-slot) center / 100% 100% no-repeat;
  image-rendering: pixelated;
  box-shadow: none;
}
html[data-local-pack]
  .session:not([data-theme])
  .inventory:not(.creative-browser, .survival-sheet)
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
