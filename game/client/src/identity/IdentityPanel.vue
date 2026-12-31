<script setup lang="ts">
import FileField from '../FileField.vue'
import { ref, shallowRef, onMounted } from 'vue'
import { t, type Message } from '../i18n'
import {
  appearance,
  createIdentity,
  editIdentity,
  loadIdentities,
  selectIdentity,
  storeIdentity,
  type Identity,
} from './vault'
import { preset, image, type Profile } from './art'
import ImportPanel from './ImportPanel.vue'
import ExportPanel from './ExportPanel.vue'
import { download } from './file'
import ProfileCard from './ProfileCard.vue'
import Portrait from './Portrait.vue'
const emit = defineEmits<{ close: []; count: [value: number] }>()
const list = shallowRef<Identity[]>([])
const active = shallowRef<Identity>()
const page = ref<'list' | 'create' | 'edit' | 'export' | 'import'>('list')
const draft = ref<Profile>()
const password = ref('')
const confirm = ref('')
const error = ref<Message['key']>()
const busy = ref(false)
async function run(task: () => Promise<void>) {
  if (busy.value) return
  busy.value = true
  error.value = undefined
  try {
    await task()
  } catch {
    error.value = 'identity.error'
  } finally {
    busy.value = false
    password.value = confirm.value = ''
  }
}
async function refresh() {
  const result = await loadIdentities()
  list.value = result.list
  active.value = result.active
  emit('count', list.value.length)
}
onMounted(() => run(refresh))
function accept(id: Identity, previous?: Identity) {
  void run(async () => {
    await storeIdentity(id, previous)
    await refresh()
    page.value = 'list'
  })
}
function transfer(mode: 'import' | 'export') {
  error.value = undefined
  page.value = mode
}
function back() {
  if (busy.value) return
  error.value = undefined
  password.value = confirm.value = ''
  if (page.value === 'list') emit('close')
  else page.value = 'list'
}
function edit(existing?: Identity) {
  error.value = undefined
  draft.value = existing
    ? { ...existing.profile }
    : {
        name: '',
        model: 'classic',
        revision: 1,
        avatar: preset('avatar', false),
        skin: preset('skin', false),
      }
  page.value = existing ? 'edit' : 'create'
}
async function save() {
  if (
    !draft.value?.name.trim() ||
    password.value.length < 10 ||
    (page.value === 'create' && password.value !== confirm.value)
  ) {
    error.value = 'identity.invalid'
    return
  }
  await run(async () => {
    const info = { ...draft.value!, name: draft.value!.name.trim() }
    const previous = page.value === 'edit' ? active.value : undefined
    const next = previous
      ? await editIdentity(previous, info, password.value)
      : await createIdentity(info, password.value)
    await storeIdentity(next, previous)
    await refresh()
    page.value = 'list'
  })
}
async function upload(kind: 'skin' | 'avatar', event: Event) {
  const file = (event.target as HTMLInputElement).files?.[0]
  if (!file) return
  busy.value = true
  error.value = undefined
  try {
    draft.value![kind] = await image(file)
  } catch {
    error.value = 'identity.image'
  } finally {
    busy.value = false
  }
}
</script>
<template>
  <div class="shelf" @keydown.esc="back">
    <h2>{{ t('identity.title') }}</h2>
    <fieldset :disabled="busy">
      <template v-if="page === 'list'">
        <p v-if="!list.length">{{ t('identity.empty') }}</p>
        <template v-if="active">
          <ProfileCard :id="active" />
          <p v-if="!active.gpg">{{ t('identity.upgrade') }}</p>
          <div class="actions">
            <button
              v-if="active.gpg"
              @click="download(active.gpg.fingerprint + '.asc', active.gpg.publicKey)"
            >
              {{ t('identity.gpgExport') }}
            </button>
            <button v-if="active.gpg" @click="transfer('export')">
              {{ t('identity.export') }}
            </button>
            <button class="quiet" @click="download('appearance.json', appearance(active))">
              {{ t('identity.share') }}
            </button>
            <button class="quiet" @click="edit(active)">{{ t('identity.edit') }}</button>
          </div>
        </template>
        <ul>
          <li
            v-for="id in list.filter((item) => item.publicKey !== active?.publicKey)"
            :key="id.publicKey"
          >
            <button
              class="quiet"
              @click="
                run(async () => {
                  await selectIdentity(id)
                  await refresh()
                })
              "
            >
              {{ t('identity.use') }}
            </button>
            <strong>{{ id.profile.name }}</strong
            ><small>{{ id.fingerprint }}</small>
          </li>
        </ul>
        <div class="actions">
          <button @click="edit()">{{ t('identity.new') }}</button>
          <button class="quiet" @click="transfer('import')">{{ t('identity.import') }}</button>
        </div>
      </template>
      <ImportPanel v-else-if="page === 'import'" @close="back" @accept="accept" />
      <ExportPanel v-else-if="page === 'export' && active" :id="active" @close="page = 'list'" />
      <form v-else-if="draft" @submit.prevent="save">
        <label>{{ t('identity.name') }}<input v-model="draft.name" maxlength="32" /></label>
        <label
          >{{ t('identity.model')
          }}<select v-model="draft.model">
            <option value="classic">{{ t('identity.classic') }}</option>
            <option value="slim">{{ t('identity.slim') }}</option>
          </select></label
        >
        <p>{{ t('identity.png') }}</p>
        <div class="art" v-for="kind in ['avatar', 'skin'] as const" :key="kind">
          <Portrait :data="draft[kind]" :label="t(`identity.${kind}`)" />
          <label
            >{{ t(`identity.${kind}`)
            }}<FileField accept="image/png" @change="upload(kind, $event)"
          /></label>
          <button
            type="button"
            class="quiet"
            @click="draft[kind] = preset(kind, draft[kind] !== preset(kind, true))"
          >
            {{ t('identity.color') }}
          </button>
        </div>
        <p>{{ t('identity.warning') }}</p>
        <label
          >{{ t('identity.local')
          }}<input type="password" v-model="password" maxlength="256" autocomplete="off"
        /></label>
        <label v-if="page === 'create'"
          >{{ t('identity.repeat')
          }}<input type="password" v-model="confirm" maxlength="256" autocomplete="new-password"
        /></label>
        <button>{{ t('settings.save') }}</button>
      </form>
      <p v-if="error" role="alert">{{ t(error) }}</p>
      <div class="actions">
        <button class="quiet" data-back @click="back">{{ t('app.back') }}</button>
      </div>
    </fieldset>
  </div>
</template>
<style scoped>
.art {
  display: flex;
  gap: 10px;
  align-items: center;
  margin: 10px 0;
}
.art label {
  flex: 1;
  min-width: 0;
}
.art button {
  flex-shrink: 0;
}
</style>
