<script setup lang="ts">
import { onUnmounted, ref, shallowRef } from 'vue'
import { failure, msg, t, type Message } from '../i18n'
import { installGithub, installLocal, type Requirement } from './installedPacks'

const { missing } = defineProps<{ missing: Requirement[] }>()
const emit = defineEmits<{ retry: []; cancel: []; remaining: [count: number] }>()
const busy = ref('')
const installed = ref(new Set<string>())
const error = shallowRef<{ digest: string; text: Message }>()
const controller = new AbortController()
onUnmounted(() => controller.abort())

async function install(pack: Requirement, event?: Event) {
  if (busy.value) return
  const input = event?.target as HTMLInputElement | undefined
  const files = input ? Array.from(input.files ?? []) : undefined
  if (input) input.value = ''
  if (files && !files.length) return
  busy.value = pack.digest
  error.value = undefined
  try {
    if (files) await installLocal(pack, files)
    else await installGithub(pack, controller.signal)
    if (controller.signal.aborted) return
    installed.value.add(pack.digest)
    if (installed.value.size === missing.length) emit('retry')
    else emit('remaining', missing.length - installed.value.size)
  } catch (e) {
    if (controller.signal.aborted) return
    error.value = {
      digest: pack.digest,
      text:
        e instanceof Error && e.message === 'cv:serverPacks' ? msg('online.wrongPack') : failure(e),
    }
  } finally {
    busy.value = ''
  }
}
</script>

<template>
  <section class="requirements">
    <p>{{ t('online.packConsent') }}</p>
    <article v-for="pack in missing" :key="pack.digest" :data-pack="pack.id">
      <header>
        <strong>{{ t(`online.${pack.kind}`) }}</strong>
        <bdi>{{ pack.id }}</bdi>
        <bdi>{{ pack.version }}</bdi>
      </header>
      <details>
        <summary>{{ t('online.digest') }}</summary>
        <code>{{ pack.digest }}</code>
      </details>
      <p v-if="installed.has(pack.digest)" class="success">{{ t('online.installed') }}</p>
      <template v-else>
        <p v-if="pack.github" class="source">
          <bdi>{{ pack.github }}</bdi>
        </p>
        <p v-else>{{ t('online.localOnly') }}</p>
        <div>
          <button v-if="pack.github" type="button" :disabled="!!busy" @click="install(pack)">
            {{ t('online.installGithub') }}
          </button>
          <label :class="{ disabled: !!busy }">
            {{ t('online.packFile') }}
            <input
              type="file"
              accept=".cvpack"
              :disabled="!!busy"
              @change="install(pack, $event)"
            />
          </label>
        </div>
        <p v-if="busy === pack.digest">{{ t('online.installing') }}</p>
        <p v-if="error?.digest === pack.digest" role="alert">{{ t(error.text) }}</p>
      </template>
    </article>
    <div>
      <button type="button" @click="emit('cancel')">{{ t('online.cancel') }}</button>
      <button type="button" :disabled="!!busy" @click="emit('retry')">
        {{ t('online.recheck') }}
      </button>
    </div>
  </section>
</template>

<style scoped>
.requirements {
  display: grid;
  gap: 12px;
  text-align: left;
  overflow-wrap: anywhere;
  min-width: 0;
}
article {
  background: #101820cf;
  border: 2px solid #657278;
  padding: 12px;
}
header,
div {
  display: flex;
  align-items: center;
  gap: 10px;
  flex-wrap: wrap;
}
div {
  justify-content: center;
}
strong,
.success {
  color: #afffa7;
}
p,
details {
  margin: 6px 0 10px;
  line-height: 1.5;
}
.source,
details {
  color: #c6edf9;
  font-size: 0.9em;
}
summary {
  cursor: pointer;
}
button {
  padding-inline: 10px;
}
label {
  position: relative;
  overflow: hidden;
  cursor: pointer;
  text-decoration: underline;
  padding: 8px;
}
label:focus-within,
label:hover {
  color: #ffffa0;
}
label.disabled {
  opacity: 0.55;
}
input {
  position: absolute;
  inset: 0;
  width: 100%;
  height: 100%;
  opacity: 0;
  cursor: pointer;
}
[role='alert'] {
  color: #ffad99;
}
</style>
