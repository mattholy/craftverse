import { computed, inject, provide, shallowRef, type InjectionKey } from 'vue'
import { compareVersions, updateUrl } from '../../../../shared/cvpack/manifest'
import { githubPack } from './packSource'
import { info, library, manifest, packKey, type Entry, type Files } from './packs'

function newest(entries: Entry[]) {
  const byId = new Map<string, Files>()
  for (const { files } of entries) {
    const { id, version } = manifest(files)
    const current = byId.get(id)
    if (!current || compareVersions(version, manifest(current).version) > 0) byId.set(id, files)
  }
  return byId
}

// One candidate per installed id, shared between the title screen and both
// management views. An older installation must never override a new source.
export function createPackUpdates(fetchRelease = githubPack) {
  const available = shallowRef(new Map<string, Files>())
  let installed = new Map<string, Files>()
  let scan: AbortController | undefined
  const count = computed(() => available.value.size)
  const candidate = (files: Files) => available.value.get(packKey(files))

  function sync(entries: Entry[]) {
    installed = newest(entries)
    const kept = new Map<string, Files>()
    for (const [key, next] of available.value) {
      const files = installed.get(manifest(next).id)
      if (
        files &&
        key === packKey(files) &&
        updateUrl(info(files)?.repo) === updateUrl(info(next)?.repo)
      )
        kept.set(key, next)
    }
    available.value = kept
  }

  function stop() {
    scan?.abort()
    scan = undefined
  }

  async function refresh(read = library) {
    stop()
    const { signal } = (scan = new AbortController())
    // Let the menu render before validating stored archives.
    await new Promise((resolve) => setTimeout(resolve, 0))
    if (signal.aborted) return
    try {
      sync(read())
    } catch {
      sync([])
      return
    }
    const queue = new Set<string>()
    for (const files of installed.values()) {
      const url = updateUrl(info(files)?.repo)
      if (url) queue.add(url)
    }
    // A missing repository or a rate limit should never block entering a
    // world. Verify the actual archive before offering it to the player.
    const jobs = queue.values()
    async function worker() {
      for (const url of jobs) {
        if (signal.aborted) return
        try {
          const next = await fetchRelease(
            url,
            AbortSignal.any([signal, AbortSignal.timeout(15000)]),
          )
          if (signal.aborted) return
          const { id, version } = manifest(next)
          const current = installed.get(id)
          // A repository can replace its release with a different archive.
          // Discard the previous offer for this URL before verifying the new one.
          const changes = new Map(available.value)
          for (const [key, previous] of changes) {
            if (updateUrl(info(previous)?.repo) === url) changes.delete(key)
          }
          if (
            current &&
            updateUrl(info(current)?.repo) === url &&
            updateUrl(info(next)?.repo) === url &&
            compareVersions(version, manifest(current).version) > 0
          )
            changes.set(packKey(current), next)
          available.value = changes
        } catch {
          // Keep the last verified result for this session while offline.
        }
      }
    }
    await Promise.all(Array.from({ length: Math.min(3, queue.size) }, worker))
  }

  return { count, candidate, refresh, sync, stop }
}

const key: InjectionKey<ReturnType<typeof createPackUpdates>> = Symbol('packUpdates')
export function providePackUpdates() {
  const updates = createPackUpdates()
  provide(key, updates)
  return updates
}
export function usePackUpdates() {
  return inject(key)!
}
