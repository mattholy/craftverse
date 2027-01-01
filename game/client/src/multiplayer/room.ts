import { Chat } from './chat'
import { invite } from './invite'
import { serve, type Applicant, type RoomMember } from './rtc'
import { shallowRef } from 'vue'
import type { Play } from '../generated/gpu.js'
import type { Character } from '../identity/visits'
import { localClient } from './transport'
import { failure, type Message } from '../i18n'

export interface Host {
  chat: Chat
  play: Play
  character: Character
  world: string
  guest: (key: string) => Promise<string>
  view: () => { yaw: number; paused: boolean }
  dirty: () => void
}
export function sharing(life: AbortSignal, save: () => Promise<boolean>) {
  const active = shallowRef<Host>()
  const problem = shallowRef<Message>()
  const code = shallowRef('')
  const applicants = shallowRef<Applicant[]>([])
  const members = shallowRef<RoomMember[]>([])
  let pending: AbortController | undefined
  function stop() {
    pending?.abort()
    code.value = ''
    applicants.value = []
    members.value = []
    pending = undefined
    active.value = undefined
  }
  life.addEventListener('abort', stop, { once: true })
  async function open(host: Host) {
    if (pending || life.aborted || !localClient()) return
    const opening = new AbortController()
    pending = opening
    problem.value = undefined
    try {
      if (!(await save())) throw new Error('cv:worldWrite')
      if (opening.signal.aborted) return
      active.value = host
      await invite(
        opening.signal,
        (v) => {
          if (opening === pending) code.value = v
        },
        serve(
          host,
          opening.signal,
          (a) => {
            if (opening === pending) applicants.value = a
          },
          (n) => {
            if (opening === pending) members.value = n
          },
        ),
      )
    } catch (e) {
      if (pending === opening) {
        if (!active.value) stop()
        problem.value = failure(e)
      }
    }
  }
  return { code, applicants, members, active, problem, open, stop }
}
