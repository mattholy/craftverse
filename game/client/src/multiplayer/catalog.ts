import { profiles } from 'virtual:cv-games'
import { loadProfile, packageView, type Profile } from '../games'
import url from '../generated/gpu_bg.wasm?url'

export async function catalog(signal: AbortSignal) {
  const name = new URLSearchParams(location.search).get('profile') ?? 'default'
  if (!Object.hasOwn(profiles, name)) throw new Error('cv:serverPacks')
  const [gpu, response, selection] = await Promise.all([
    import('../generated/gpu.js'),
    fetch(url, { signal }),
    loadProfile(profiles[name]!),
  ])
  if (!response.ok) throw new Error('cv:resource')
  await gpu.default({ module_or_path: await response.arrayBuffer() })
  signal.throwIfAborted()
  const bytes = gpu.Play.network_catalog(JSON.stringify(selection))
  if (bytes?.length !== 66) throw new Error('cv:serverPacks')
  return { manifest: new Uint8Array(bytes), selection }
}

export function itemNames(selection: Profile) {
  return packageView(selection).name
}
