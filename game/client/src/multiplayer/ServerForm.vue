<script setup lang="ts">
import { onUnmounted, ref, shallowRef } from 'vue'
import { failure, msg, t, type Message } from '../i18n'
import { joinIdentity } from '../identity/vault'
import { rememberVisit, type Character } from '../identity/visits'
import { Replica } from './replica'
import ChatPanel from './ChatPanel.vue'
import GuestView from './GuestView.vue'
import { joinRoom } from './rtc'
import { connect, destination } from './transport'

const props = defineProps<{ room: boolean; character: Character }>()
const emit = defineEmits<{ busy: [value: boolean]; joined: [] }>()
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
      await connect(target, controller.signal)
      status.value = msg('online.ok')
      return
    }
    const unlock = joinIdentity(props.character.publicKey, password.value)
    password.value = ''
    const identity = await unlock
    controller.signal.throwIfAborted()
    await (props.room ? joinRoom : connect)(target, controller.signal, {
      game: (game.value = new Replica()),
      identity,
      takeover: takeover.value,
      update(list, self, world, route) {
        path.value = route ?? ''
        if (!players.value) {
          rememberVisit({ server: url, world }, props.character)
          emit('joined')
        }
        players.value = list
        current.value = self
        status.value = msg('online.connected', { count: Object.keys(list).length })
      },
    })
  } catch (error) {
    status.value = controller.signal.aborted
      ? msg('online.left')
      : error instanceof Error && error.message.startsWith('cv:')
        ? failure(error)
        : msg(props.room ? 'errors.roomPath' : 'errors.transport')
  } finally {
    emit('busy', false)
    pending.value = undefined
    players.value = undefined
  }
}
onUnmounted(() => pending.value?.abort())
</script>

<template>
  <form :class="room ? 'invitation' : 'server'" @submit.prevent="check(true)">
    <template v-if="!players">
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
    <p role="status">{{ t(status ?? msg(room ? 'online.roomPending' : 'online.hint')) }}</p>
    <template v-if="players">
      <GuestView :game="game" /><ChatPanel :chat="game.chat" />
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
    <button v-if="pending" type="button" @click="pending.abort()">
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
