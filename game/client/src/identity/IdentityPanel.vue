<script setup lang="ts">
import FileField from '../FileField.vue'
import { ref, shallowRef, onMounted, computed, watch, nextTick } from 'vue'
import { t, type Message } from '../i18n'
import {
  deleteIdentity,
  createIdentity,
  editIdentity,
  loadIdentities,
  selectIdentity,
  storeIdentity,
  type Identity,
} from './vault'
import { preset, image, pixels, type Profile } from './art'
import ImportPanel from './ImportPanel.vue'
import ExportPanel from './ExportPanel.vue'
import SkinPreview from './SkinPreview.vue'
import { validSkin } from './skin'
import ProfileCard from './ProfileCard.vue'
import Portrait from './Portrait.vue'
const emit = defineEmits<{ close: []; count: [value: number] }>()
const list = shallowRef<Identity[]>([])
const active = shallowRef<Identity>()
const titles = {
  list: 'identity.title',
  create: 'identity.new',
  edit: 'identity.editTitle',
  export: 'identity.exportTitle',
  import: 'identity.import',
  remove: 'identity.removeTitle',
} as const
const page = ref<keyof typeof titles>('list')
const target = shallowRef<Identity>()
const root = ref<HTMLElement>()
const entries = ref<HTMLElement>()

const draft = ref<Profile>()
const password = ref('')
const confirm = ref('')
const error = ref<Message['key']>()
const busy = ref(false)
const mismatch = computed(
  () => draft.value && !validSkin(pixels(draft.value.skin), draft.value.model),
)
watch(page, async () => {
  await nextTick()
  if (entries.value) entries.value.scrollTop = 0
  root.value?.focus()
})
function select(id: Identity) {
  if (id.publicKey === active.value?.publicKey) return
  void run(async () => {
    await selectIdentity(id)
    await refresh()
  })
}
function open(id: Identity, mode: 'remove' | 'export') {
  target.value = id
  error.value = undefined
  page.value = mode
}
async function remove() {
  if (page.value !== 'remove' || !target.value) return
  await run(async () => {
    await deleteIdentity(target.value!)
    await refresh()
    backToList()
  })
}
function backToList() {
  target.value = undefined
  draft.value = undefined
  page.value = 'list'
}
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
onMounted(() => {
  root.value?.focus()
  void run(refresh)
})
function accept(id: Identity, previous?: Identity) {
  void run(async () => {
    await storeIdentity(id, previous)
    await refresh()
    backToList()
  })
}
function back() {
  if (busy.value) return
  error.value = undefined
  password.value = confirm.value = ''
  if (page.value === 'list') emit('close')
  else backToList()
}
function startImport() {
  error.value = undefined
  page.value = 'import'
}
function edit(existing?: Identity) {
  target.value = existing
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
  if (mismatch.value) return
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
    const previous = target.value
    const next = previous
      ? await editIdentity(previous, info, password.value)
      : await createIdentity(info, password.value)
    await storeIdentity(next, previous)
    await refresh()
    backToList()
  })
}
async function upload(kind: 'skin' | 'avatar', event: Event) {
  const input = event.target as HTMLInputElement
  const file = input.files?.[0]
  if (!file) return
  input.value = ''
  busy.value = true
  error.value = undefined
  try {
    const data = await image(file)
    if (kind === 'skin') {
      const texture = pixels(data)
      if (!validSkin(texture, draft.value!.model)) {
        if (validSkin(texture, 'slim')) draft.value!.model = 'slim'
        else {
          error.value = 'identity.invalidSkin'
          return
        }
      }
    }
    draft.value![kind] = data
  } catch {
    error.value = 'identity.image'
  } finally {
    busy.value = false
  }
}
function recolor(kind: 'avatar' | 'skin') {
  error.value = undefined
  draft.value![kind] = preset(kind, draft.value![kind] !== preset(kind, true))
}
</script>
<template>
  <div ref="root" tabindex="-1" class="shelf browser-menu characters" @keydown.esc="back">
    <h2>{{ t(titles[page]) }}</h2>
    <div class="entries" ref="entries">
      <fieldset :disabled="busy" class="character-content">
        <template v-if="page === 'list'">
          <p v-if="!list.length && !busy">{{ t('identity.empty') }}</p>
          <ProfileCard
            v-for="id in list"
            :key="id.publicKey"
            :id="id"
            :current="id.publicKey === active?.publicKey"
            @select="select(id)"
          >
            <div class="character-actions">
              <button @click="open(id, 'export')">{{ t('identity.export') }}</button>
              <button @click="edit(id)">{{ t('identity.edit') }}</button>
              <button class="remove" @click="open(id, 'remove')">{{ t('identity.remove') }}</button>
            </div>
          </ProfileCard>
        </template>
        <ImportPanel v-else-if="page === 'import'" @close="back" @accept="accept" />
        <ExportPanel
          v-else-if="page === 'export' && target"
          :id="target"
          v-model:busy="busy"
          @close="backToList"
        />
        <template v-else-if="page === 'remove' && target">
          <ProfileCard :id="target" />
          <p>{{ t('identity.deleteWarning', { name: target.profile.name }) }}</p>
        </template>
        <form v-else-if="draft" id="edit-character" @submit.prevent="save">
          <div class="appearance">
            <div class="preview">
              <SkinPreview :profile="draft" /><small>{{ t('identity.turn') }}</small>
            </div>
            <div class="fields">
              <label
                >{{ t('identity.name')
                }}<input v-model="draft.name" maxlength="32" autocomplete="off"
              /></label>
              <label
                >{{ t('identity.model')
                }}<select v-model="draft.model">
                  <option value="classic">{{ t('identity.classic') }}</option>
                  <option value="slim">{{ t('identity.slim') }}</option>
                </select></label
              >
              <div class="art" v-for="kind in ['avatar', 'skin'] as const" :key="kind">
                <label>
                  <span
                    ><Portrait v-if="kind === 'avatar'" :data="draft.avatar" :label="''" />{{
                      t(`identity.${kind}`)
                    }}</span
                  >
                  <FileField accept="image/png" :show-name="false" @change="upload(kind, $event)" />
                </label>
                <button type="button" @click="recolor(kind)">{{ t('identity.color') }}</button>
              </div>
              <p>{{ t('identity.png') }}</p>
            </div>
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
        </form>
      </fieldset>
    </div>
    <p v-if="error" role="alert">{{ t(error) }}</p>
    <p v-else-if="draft && mismatch" role="alert">{{ t('identity.invalidSkin') }}</p>
    <div class="character-actions character-footer">
      <template v-if="page === 'list'">
        <button :disabled="busy" @click="edit()">{{ t('identity.new') }}</button>
        <button :disabled="busy" @click="startImport">
          {{ t('identity.import') }}
        </button>
      </template>
      <button v-if="draft" class="save" form="edit-character" :disabled="busy || mismatch">
        {{ t('settings.save') }}
      </button>
      <button
        v-if="page === 'export' && target?.gpg"
        class="save"
        form="export-character"
        :disabled="busy"
      >
        {{ t('identity.download') }}
      </button>
      <button data-back :disabled="busy" @click="back">{{ t('app.back') }}</button>
      <button v-if="page === 'remove'" class="remove" :disabled="busy" @click="remove">
        {{ t('identity.confirmDelete') }}
      </button>
    </div>
  </div>
</template>
<style>
.characters {
  --character-width: min(94%, calc(350 * var(--unit)));
  font-size: calc(9 * var(--unit));
}
.characters .character-content {
  width: var(--character-width);
  margin: auto 0;
}
.characters .entries:has([aria-pressed]) .character-content {
  margin: 0;
}
.characters .card + .card {
  border-top: 2px solid #ffffff42;
}
.characters .character-actions {
  display: flex;
  gap: calc(4 * var(--unit));
  margin-top: 10px;
}
.characters .character-actions button {
  flex: 1;
}
.characters .character-footer {
  width: min(94%, calc(308 * var(--unit)));
  margin: calc(7 * var(--unit)) 0;
}
.characters .character-footer button:only-child {
  max-width: var(--menu-width);
  margin: auto;
}
.characters p {
  color: #eee;
  text-align: left;
  margin: 10px 0;
  line-height: 1.45;
}
.characters [role='alert'] {
  color: #ffaaaa;
  max-width: 94%;
  text-align: center;
  margin: 6px 0;
}
.characters .appearance {
  display: grid;
  grid-template-columns: 32% 1fr;
  align-items: center;
  gap: 16px;
}
.characters .preview .skin-preview {
  height: 254px;
  --zoom: 1.72;
}
.characters .fields {
  min-width: 0;
}
.characters label {
  margin: 10px 0;
  gap: 6px;
  text-align: left;
}
.characters .art {
  display: grid;
  align-items: center;
  grid-template-columns: 1fr auto;
  gap: 6px;
  margin: 10px 0;
}
.characters .art label {
  min-width: 0;
  margin: 0;
}
.characters .art label > span:first-child {
  display: flex;
  align-items: center;
  gap: 6px;
}
.characters .art canvas {
  width: 32px;
  height: 32px;
}
.characters .art .file-field {
  width: 52%;
}
.characters .preview small {
  margin: 0;
}
.characters :is(.save, .remove):enabled {
  position: relative;
  isolation: isolate;
}
.characters :is(.save, .remove):enabled::before {
  content: '';
  position: absolute;
  inset: 0;
  z-index: -1;
  background: var(--tint);
  mix-blend-mode: overlay;
}
.characters .save {
  --tint: #26ad13;
}
.characters .remove {
  --tint: #ed2722;
}
@media (max-width: 580px) {
  .characters .appearance {
    grid-template-columns: 1fr;
    gap: 0;
  }
  .characters .preview .skin-preview {
    height: 170px;
    --zoom: 1.15;
  }
  .characters .character-actions button {
    font-size: 14px;
    padding: 4px 2px;
  }
}
</style>
