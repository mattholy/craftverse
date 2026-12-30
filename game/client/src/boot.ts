import { failure, type Message } from './i18n'
import { shallowRef, ref } from 'vue'

export function useBoot(probe: () => Promise<Message>) {
  const state = ref<'loading' | 'ready' | 'failed' | 'retrying'>('loading')
  const detail = shallowRef<Message>()
  let busy = false
  async function start() {
    if (busy) return
    busy = true
    state.value = state.value === 'failed' ? 'retrying' : 'loading'
    detail.value = undefined
    try {
      detail.value = await probe()
      state.value = 'ready'
    } catch (error) {
      state.value = 'failed'
      detail.value = failure(error)
    } finally {
      busy = false
    }
  }
  return { state, detail, start }
}
