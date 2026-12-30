import { failure, type Message } from './i18n'
import { onMounted, onUnmounted, shallowRef, ref } from 'vue'

export function useBoot(probe: (signal: AbortSignal) => Promise<Message>) {
  const state = ref<'loading' | 'ready' | 'failed' | 'retrying'>('loading')
  const detail = shallowRef<Message>()
  let active: AbortController | undefined
  let interrupted = false

  async function start() {
    if (active || interrupted) return
    const attempt = new AbortController()
    active = attempt
    state.value = state.value === 'failed' ? 'retrying' : 'loading'
    detail.value = undefined
    try {
      const result = await probe(attempt.signal)
      if (active !== attempt) return
      detail.value = result
      state.value = 'ready'
    } catch (error) {
      if (active !== attempt) return
      state.value = 'failed'
      detail.value = failure(error)
    } finally {
      if (active === attempt) active = undefined
    }
  }

  function interrupt() {
    if (!active) return
    interrupted = true
    const attempt = active
    active = undefined
    attempt.abort()
  }
  function resume() {
    if (!interrupted) return
    interrupted = false
    void start()
  }
  onMounted(() => {
    window.addEventListener('pagehide', interrupt)
    window.addEventListener('pageshow', resume)
  })
  onUnmounted(() => {
    window.removeEventListener('pagehide', interrupt)
    window.removeEventListener('pageshow', resume)
    interrupt()
  })
  return { state, detail, start }
}
