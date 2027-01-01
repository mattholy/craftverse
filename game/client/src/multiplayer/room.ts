import { shallowRef } from 'vue'
import type { Play } from '../generated/gpu.js'
import type { Character } from '../identity/visits'
import { localClient } from './transport'
import { failure, type Message } from '../i18n'

export interface Host {
  play: Play
  character: Character
  world: string
  dirty: () => void
}
export function sharing(life: AbortSignal, save: () => Promise<boolean>) {
  const active = shallowRef<Host>()
  const problem = shallowRef<Message>()
  let pending: AbortController | undefined
  function stop() {
    pending?.abort()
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
      if (!opening.signal.aborted) active.value = host
    } catch (e) {
      if (pending === opening) {
        stop()
        problem.value = failure(e)
      }
    }
  }
  return { active, problem, open, stop }
}
