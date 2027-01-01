<script setup lang="ts">
import { computed, onUnmounted, ref, shallowRef, watch } from 'vue'
import { failure, msg, t, type Message } from '../i18n'
import { joinIdentity } from '../identity/vault'
import { rememberVisit, type Character } from '../identity/visits'
import { Replica } from './replica'
import ChatPanel from './ChatPanel.vue'
import GuestView from './GuestView.vue'
import { joinRoom } from './rtc'
import { connect, destination } from './transport'
import { installedShaders, type Requirement } from './installedPacks'
import { activateBloom, bloomSettings } from './serverVisuals'
import RequiredPacks from './RequiredPacks.vue'

const props = defineProps<{ room: boolean; character: Character }>()
const emit = defineEmits<{ busy: [value: boolean]; joined: []; waiting: [value: boolean] }>()
const address = ref('')
const password = ref('')
const status = shallowRef<Message>()
const pending = shallowRef<AbortController>()
const players = shallowRef<Record<string, string>>()
const takeover = ref(false)
const game = shallowRef(new Replica())
const path = ref('')
const gift = ref(0)
const current = ref('')
const waiting = ref(false)
const active = shallowRef<Requirement[]>([])
const resources = computed(() => active.value.filter((p) => p.kind === 'resource'))
const bloom = ref<number>()
const review = shallowRef<{ missing: Requirement[]; retry: () => void }>()
const installed = shallowRef<string[]>([])
const preferences = new Map<string, ReturnType<typeof bloomSettings>>()
function preference(id: string) {
  if (!preferences.has(id)) preferences.set(id, bloomSettings(id))
  return preferences.get(id)!
}
const shaders = computed(() => {
  if (props.room || players.value) return []
  if (review.value)
    return review.value.missing.filter((p) => p.kind === 'shader').map((p) => preference(p.id))
  return pending.value ? [] : installed.value.map(preference)
})
watch(
  review,
  async (checking, _, onCleanup) => {
    if (props.room || checking) return
    let stale = false
    onCleanup(() => (stale = true))
    const ids = await installedShaders().catch(() => [])
    if (!stale) installed.value = ids
  },
  { immediate: true },
)
async function reviewPacks(missing: Requirement[], signal: AbortSignal) {
  signal.throwIfAborted()
  wait('sync')
  status.value = msg('online.missing', { count: missing.length })
  await new Promise<void>((resolve) => {
    const retry = () => {
      signal.removeEventListener('abort', retry)
      review.value = undefined
      resolve()
    }
    review.value = { missing, retry }
    signal.addEventListener('abort', retry, { once: true })
  })
  signal.throwIfAborted()
  wait('sync')
}
function wait(state?: 'idle' | 'switching' | 'sync') {
  waiting.value = !!state
  emit('waiting', !!state)
  if (state) {
    players.value = undefined
    gift.value = 0
    status.value = msg(
      state === 'idle' ? 'online.idle' : state === 'sync' ? 'online.sync' : 'online.switching',
    )
  }
}
async function check(join: boolean) {
  if (pending.value) return
  const controller = new AbortController()
  pending.value = controller
  emit('busy', true)
  status.value = msg('online.checking')
  try {
    const target = address.value.trim()
    const url = props.room ? 'room' : destination(target).url
    if (!join) {
      for (;;) {
        const result = await connect(target, controller.signal)
        if (typeof result === 'object') {
          await reviewPacks(result.missing, controller.signal)
          continue
        }
        if (result === 'recheck') continue
        status.value = msg(result === 'idle' ? 'online.standby' : 'online.ok')
        return
      }
    }
    const unlock = joinIdentity(props.character.publicKey, password.value)
    password.value = ''
    const identity = await unlock
    controller.signal.throwIfAborted()
    let switching = false
    for (;;) {
      controller.signal.throwIfAborted()
      // In-flight packets from the departing world can only reach its own replica.
      const result = await (props.room ? joinRoom : connect)(target, controller.signal, {
        game: (game.value = new Replica()),
        identity,
        packages(required) {
          active.value = required
          const shader = required.find((p) => p.kind === 'shader')
          bloom.value = shader ? activateBloom(game.value, preference(shader.id)) : undefined
        },
        waiting: wait,
        takeover: !switching && takeover.value,
        update(list, self, world, route) {
          path.value = route ?? ''
          if (!players.value) {
            wait()
            rememberVisit({ server: url, world }, props.character)
            emit('joined')
          }
          players.value = list
          current.value = self
          status.value = msg('online.connected', { count: Object.keys(list).length })
        },
      })
      if (typeof result === 'object') {
        await reviewPacks(result.missing, controller.signal)
        continue
      }
      if (result !== 'switch' && result !== 'recheck') break
      switching = true
      wait(result === 'switch' ? 'switching' : 'sync')
      // Leave a visible transition and time for the previous transport to release its permit.
      await new Promise((resolve) => setTimeout(resolve, 750))
    }
  } catch (error) {
    status.value = controller.signal.aborted
      ? msg('online.left')
      : error instanceof Error && error.message.startsWith('cv:')
        ? failure(error)
        : msg(props.room ? 'errors.roomPath' : 'errors.transport')
  } finally {
    wait()
    emit('busy', false)
    active.value = []
    bloom.value = undefined
    pending.value = undefined
    players.value = undefined
  }
}
onUnmounted(() => pending.value?.abort())
</script>

<template>
  <form :class="room ? 'invitation' : 'server'" @submit.prevent="check(true)">
    <template v-if="!players && !waiting">
      <label
        >{{ t(room ? 'online.code' : 'online.address') }}
        <input
          v-model="address"
          :disabled="!!pending"
          autocomplete="off"
          spellcheck="false"
          maxlength="110"
          @input="status = undefined"
        />
      </label>
      <label
        >{{ t('identity.local') }}
        <input
          v-model="password"
          type="password"
          :disabled="!!pending"
          autocomplete="off"
          maxlength="256"
        />
      </label>
      <label style="display: block"
        ><input type="checkbox" v-model="takeover" :disabled="!!pending" />
        {{ t('online.takeover') }}</label
      >
      <div v-if="!pending">
        <button v-if="!room" type="button" :disabled="!address.trim()" @click="check(false)">
          {{ t('online.check') }}
        </button>
        <button type="submit" :disabled="!password || !address.trim()">
          {{ t(room ? 'online.enter' : 'online.join') }}
        </button>
      </div>
    </template>
    <p role="status" :class="{ waiting }">
      {{ t(status ?? msg(room ? 'online.roomPending' : 'online.hint')) }}
    </p>
    <details v-if="shaders.length" class="shader-preferences" :open="!!review">
      <summary>{{ t('online.shaderPreferences') }}</summary>
      <label v-for="shader in shaders" :key="shader.id" :data-shader="shader.id">
        <span
          ><bdi>{{ shader.id }}</bdi> ·
          {{ t('online.bloom', { value: shader.strength.value }) }}</span
        >
        <input
          type="range"
          min="0"
          max="100"
          :value="shader.strength.value"
          @input="shader.set(($event.target as HTMLInputElement).valueAsNumber)"
        />
      </label>
    </details>
    <RequiredPacks
      v-if="review"
      :missing="review.missing"
      @remaining="status = msg('online.missing', { count: $event })"
      @retry="review.retry()"
      @cancel="pending?.abort()"
    />
    <template v-if="players">
      <GuestView :game="game" /><ChatPanel :chat="game.chat" />
      <details class="active-packs" v-if="active.length">
        <summary>{{ t('online.activePacks') }}</summary>
        <p v-for="pack in active.filter((p) => p.kind !== 'resource')" :key="pack.digest">
          {{ t(`online.${pack.kind}`) }} · {{ pack.id }} · {{ pack.version }}
        </p>
        <p v-if="bloom !== undefined" class="bloom-strength">
          {{ t('online.bloom', { value: bloom }) }}
        </p>
        <strong>{{ t('online.layerOrder') }}</strong>
        <div class="layers">
          <span v-for="pack in resources" :key="pack.digest"
            >{{ pack.id }} · {{ pack.version }}</span
          >
          <span>{{ t('online.baseResource') }}</span>
        </div>
      </details>
      <output v-if="path">{{ path }}</output>
      <label v-if="game.pose.value?.build && game.bag.value.some(Boolean)">
        {{ t('online.gift') }}
        <select v-model="gift" class="gift">
          <option v-for="(stack, i) in game.bag.value" :key="i" :value="i" :disabled="!stack">
            {{ stack ? t('online.stack', stack) : t('online.empty') }}
          </option>
        </select>
      </label>
      <ol>
        <li v-for="(name, id) in players" :key="id">
          {{ t(id === current ? 'online.self' : 'online.peer', { name, id }) }}
          <button
            class="give"
            v-if="id !== current && game.pose.value?.build && game.bag.value[gift]"
            type="button"
            :disabled="game.pending.value"
            @click="game.order({ give: { to: id, slot: gift } })"
          >
            {{ t('online.give') }}
          </button>
        </li>
      </ol>
    </template>
    <button v-if="pending && !waiting" type="button" @click="pending.abort()">
      {{ t(players ? (room ? 'online.quit' : 'online.leave') : 'online.cancel') }}
    </button>
  </form>
</template>

<style scoped>
.invitation,
.server {
  display: grid;
  gap: 12px;
  text-align: center;
  margin-top: 16px;
}
.active-packs,
.shader-preferences {
  text-align: left;
  overflow-wrap: anywhere;
  line-height: 1.7;
}
.active-packs summary,
.shader-preferences summary {
  cursor: pointer;
  color: #c6edf9;
}
.shader-preferences label {
  margin-block: 8px;
}
.layers {
  display: grid;
  gap: 0;
  justify-content: stretch;
}
.layers span {
  border-bottom: 1px solid #ffffff42;
  padding: 4px 8px;
}
.layers span:last-child {
  color: #bbcad6;
}
.waiting {
  color: #ffffa0;
  margin: 12px auto;
  max-width: 32em;
  line-height: 1.6;
}
label {
  display: grid;
  gap: 6px;
}
input {
  min-width: 0;
  padding: 8px;
}
div {
  display: flex;
  justify-content: center;
  flex-wrap: wrap;
  gap: 10px;
}
button {
  justify-self: center;
  padding-inline: 1em;
}
p,
ol {
  margin: 0;
  padding: 0;
}
li {
  list-style: none;
  overflow-wrap: anywhere;
  padding: 6px;
}
</style>
