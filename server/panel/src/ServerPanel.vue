<script setup lang="ts">
import { ref, computed, h } from 'vue'
import { NButton, NMenu, NIcon, NDrawer, NDrawerContent, NSpin, NAlert, NCard } from 'naive-ui'
import {
  GridOutline,
  EarthOutline,
  PeopleOutline,
  ChatbubblesOutline,
  LayersOutline,
  ShieldCheckmarkOutline,
  LogOutOutline,
  MenuOutline,
} from '@vicons/ionicons5'
import { useI18n } from 'vue-i18n'
import { panelRoot, type Section } from './panel'
import BrandMark from './BrandMark.vue'
import LanguageButton from './LanguageButton.vue'
import WorldArt from './WorldArt.vue'
import PasswordForm from './PasswordForm.vue'
import ServerOverview from './ServerOverview.vue'
import Worlds from './Worlds.vue'
import MemberList from './MemberList.vue'
import GamePackages from './GamePackages.vue'
import ChatConsole from './ChatConsole.vue'
import AccountSettings from './AccountSettings.vue'
const { t } = useI18n()
const { state, page, data, pending, disconnected, refresh, authenticate, confirm } = panelRoot()
const opened = ref(false)
const pages = {
  overview: ServerOverview,
  worlds: Worlds,
  members: MemberList,
  chat: ChatConsole,
  packages: GamePackages,
  security: AccountSettings,
}
const icons = {
  overview: GridOutline,
  worlds: EarthOutline,
  members: PeopleOutline,
  chat: ChatbubblesOutline,
  packages: LayersOutline,
  security: ShieldCheckmarkOutline,
}
const options = computed(() =>
  (Object.keys(pages) as Section[]).map((key) => ({
    key,
    label: t('nav.' + key),
    icon: () => h(NIcon, { component: icons[key] }),
  })),
)
function choose(key: Section) {
  page.value = key
  opened.value = false
}
function logout() {
  opened.value = false
  confirm(t('auth.logout'), t('auth.leave'), () => authenticate('logout'))
}
</script>
<template>
  <main v-if="!state" class="center"><NSpin :description="t('common.loading')" /></main>
  <main v-else-if="state !== 'ready'" class="login">
    <div class="login-header"><BrandMark /><LanguageButton /></div>
    <NCard class="welcome" content-style="padding:0">
      <div class="login-grid">
        <div class="landscape"><WorldArt /></div>
        <section class="login-form">
          <h1>{{ t(state === 'guest' ? 'auth.welcome' : 'auth.change') }}</h1>
          <p>{{ t(state === 'guest' ? 'auth.intro' : 'auth.required') }}</p>
          <PasswordForm :key="state" />
          <NButton v-if="state === 'change'" block quaternary @click="authenticate('logout')">{{
            t('auth.logout')
          }}</NButton>
        </section>
      </div>
    </NCard>
  </main>
  <div v-else class="console">
    <aside class="rail">
      <BrandMark />
      <nav :aria-label="t('nav.navigation')">
        <NMenu
          :value="page"
          :options="options"
          :indent="16"
          :icon-size="20"
          @update:value="choose"
        />
      </nav>
      <NButton quaternary size="large" @click="logout" :disabled="!!pending"
        ><template #icon
          ><NIcon><LogOutOutline /></NIcon></template
        >{{ t('auth.logout') }}</NButton
      >
    </aside>
    <NDrawer v-model:show="opened" width="min(310px, 90vw)" placement="left">
      <NDrawerContent closable>
        <template #header><BrandMark /></template>
        <NMenu
          :value="page"
          :options="options"
          :indent="14"
          :icon-size="20"
          @update:value="choose"
        />
        <template #footer>
          <NButton quaternary :disabled="!!pending" @click="logout"
            ><template #icon
              ><NIcon><LogOutOutline /></NIcon></template
            >{{ t('auth.logout') }}</NButton
          >
        </template>
      </NDrawerContent>
    </NDrawer>
    <main class="workspace">
      <header class="topbar">
        <div class="row">
          <NButton
            class="nav-toggle"
            quaternary
            circle
            :aria-label="t('nav.navigation')"
            @click="opened = true"
          >
            <template #icon
              ><NIcon size="22"><MenuOutline /></NIcon
            ></template>
          </NButton>
          <span class="dot" :class="{ muted: disconnected || !data }"></span>
          <span>{{
            t(disconnected ? 'common.lost' : data ? 'common.online' : 'common.loading')
          }}</span>
        </div>
        <LanguageButton />
      </header>
      <div class="content">
        <NAlert v-if="disconnected" type="warning">
          {{ t('errors.offline') }}
          <NButton text @click="refresh" :disabled="!!pending">{{ t('common.retry') }}</NButton>
        </NAlert>
        <template v-if="data">
          <NAlert v-if="data.auditPending" type="warning">{{ t('errors.auditPending') }}</NAlert>
          <h1>{{ t('nav.' + page) }}</h1>
          <component
            :is="pages[page]"
            :key="page === 'members' || page === 'chat' ? (data.active ?? page) : page"
            :status="data"
          />
        </template>
        <NSpin v-else-if="!disconnected" />
      </div>
    </main>
  </div>
</template>
