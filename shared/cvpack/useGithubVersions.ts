import { computed, ref, watch } from 'vue'
import { githubSource, githubVersions, pinnedSource, validSource } from './source'

// Invalidate the selection immediately on edit. Ignore late responses even
// when a transport doesn't observe cancellation until after parsing JSON.
export function useGithubVersions(
  input: () => string,
  load: typeof githubVersions = githubVersions,
) {
  const versions = ref<string[]>([])
  const selected = ref('')
  const loading = ref(false)
  const failure = ref<Error>()
  const retry = ref(0)
  const address = computed(() => input().trim().split(/[?#]/, 1)[0]!)
  const pinned = computed(() => (selected.value ? pinnedSource(address.value, selected.value) : ''))
  watch(
    [address, retry],
    ([url], _, cleanup) => {
      versions.value = []
      selected.value = ''
      failure.value = undefined
      loading.value = false
      if (!url) return
      if (!validSource(url)) {
        failure.value = new Error('github')
        return
      }
      const explicit = githubSource(url).version
      if (explicit) {
        versions.value = [explicit]
        selected.value = explicit
        return
      }
      loading.value = true
      const request = new AbortController()
      const timer = setTimeout(async () => {
        try {
          const list = await load(
            url,
            AbortSignal.any([request.signal, AbortSignal.timeout(30000)]),
          )
          if (request.signal.aborted) return
          if (!list.length) throw new Error('github')
          versions.value = list
          selected.value = list[0]!
        } catch (error) {
          if (!request.signal.aborted)
            failure.value = error instanceof Error ? error : new Error('github')
        } finally {
          if (!request.signal.aborted) loading.value = false
        }
      }, 500)
      cleanup(() => {
        clearTimeout(timer)
        request.abort()
      })
    },
    { flush: 'sync' },
  )
  return { versions, selected, loading, failure, pinned, refresh: () => retry.value++ }
}
