import { ref } from 'vue'

export function useBoot(probe: () => Promise<string>) {
  const state = ref<'loading' | 'ready' | 'failed' | 'retrying'>('loading')
  const detail = ref('')
  let busy = false
  async function start() {
    if (busy) return
    busy = true
    state.value = state.value === 'failed' ? 'retrying' : 'loading'
    detail.value = ''
    try {
      detail.value = await probe()
      state.value = 'ready'
    } catch (error) {
      state.value = 'failed'
      detail.value = String(error)
    } finally {
      busy = false
    }
  }
  return { state, detail, start }
}
