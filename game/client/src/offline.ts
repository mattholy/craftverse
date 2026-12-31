import { ref, shallowRef, onMounted, onUnmounted } from 'vue'

export function useOffline(leave: () => Promise<boolean>) {
  const waiting = shallowRef<ServiceWorker>()
  const switching = ref(false)
  const blocked = ref(false)
  const life = new AbortController()
  const options = { signal: life.signal }
  let timer = 0
  async function register() {
    const scope = import.meta.env.BASE_URL
    const reg = await navigator.serviceWorker.register(scope + 'sw.js', {
      scope,
      updateViaCache: 'none',
    })
    if (life.signal.aborted) return
    function check() {
      if (reg.waiting && reg.active) waiting.value = reg.waiting
      const worker = reg.installing
      worker?.addEventListener(
        'statechange',
        () => {
          if (worker.state === 'installed' && reg.active) waiting.value = worker
          if (worker.state === 'redundant' && waiting.value === worker) waiting.value = undefined
        },
        options,
      )
    }
    reg.addEventListener('updatefound', check, options)
    check()
    const refresh = () => void reg.update().catch(() => {})
    window.addEventListener('online', refresh, options)
    timer = window.setInterval(refresh, 15 * 60 * 1000)
  }
  onMounted(() => {
    if (import.meta.env.PROD && navigator.serviceWorker) void register().catch(() => {})
  })
  onUnmounted(() => {
    life.abort()
    clearInterval(timer)
  })
  async function apply() {
    if (!waiting.value || switching.value) return
    const worker = waiting.value
    switching.value = true
    blocked.value = false
    try {
      if (!(await leave())) return
      await new Promise<void>((resolve, reject) => {
        const channel = new MessageChannel()
        const timeout = window.setTimeout(() => finish(false), 15000)
        function changed() {
          if (worker.state === 'activated') finish(true)
          if (worker.state === 'redundant') finish(false)
        }
        function finish(ok: boolean) {
          clearTimeout(timeout)
          channel.port1.close()
          worker.removeEventListener('statechange', changed)
          if (ok) resolve()
          else reject()
        }
        worker.addEventListener('statechange', changed)
        channel.port1.onmessage = () => finish(false)
        worker.postMessage('activate', [channel.port2])
      })
      location.reload()
    } catch {
      blocked.value = true
    } finally {
      switching.value = false
    }
  }
  return { waiting, apply, switching, blocked }
}
