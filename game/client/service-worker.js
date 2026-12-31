// The build embeds the trusted manifest so an update always changes this script.
const release = globalThis.craftverseRelease
const scope = globalThis.registration.scope
const prefix = 'craftverse-app:' + scope + ':'
const current = prefix + release.id
const assets = new Map(
  Object.entries(release.files).map(([name, hash]) => [
    new URL(name === 'index.html' ? './' : name, scope).href,
    hash,
  ]),
)
async function install() {
  if (new URL(scope).pathname !== release.base) throw new Error()
  const cache = await globalThis.caches.open(current)
  try {
    for (const [url, expected] of assets) {
      if (!url.startsWith(scope)) throw new Error()
      const response = await fetch(url, { cache: 'no-store' })
      if (!response.ok || response.redirected) throw new Error()
      const hash = await crypto.subtle.digest('SHA-256', await response.clone().arrayBuffer())
      if (
        Array.from(new Uint8Array(hash), (b) => b.toString(16).padStart(2, '0')).join('') !==
        expected
      )
        throw new Error()
      await cache.put(url, response)
    }
  } catch (e) {
    await globalThis.caches.delete(current)
    throw e
  }
}
globalThis.addEventListener('install', (e) => e.waitUntil(install()))
globalThis.addEventListener('fetch', (event) => {
  const req = event.request
  if (req.method !== 'GET') return
  const url = new URL(req.url)
  if (
    req.mode === 'navigate' &&
    (url.href.split('?')[0] === scope || url.pathname === release.base + 'index.html')
  )
    url.href = scope
  if (!assets.has(url.href)) return
  event.respondWith(
    globalThis.caches
      .open(current)
      .then(async (cache) => (await cache.match(url.href)) ?? fetch(req)),
  )
})

// Do not replace the controller of another live session.
globalThis.addEventListener('message', (event) => {
  if (event.data !== 'activate') return
  event.waitUntil(
    (async () => {
      const tabs = await globalThis.clients.matchAll({ type: 'window', includeUncontrolled: true })
      if (tabs.some((tab) => tab.id !== event.source.id && tab.url.startsWith(scope))) {
        event.ports[0]?.postMessage('busy')
        return
      }
      await globalThis.skipWaiting()
    })(),
  )
})

// Only retire generations owned by this exact scope. OPFS, identity stores,
// package caches and sibling deployments have independent lifetimes.
globalThis.addEventListener('activate', (event) => {
  event.waitUntil(
    (async () => {
      for (const name of await globalThis.caches.keys()) {
        if (
          name !== current &&
          name.startsWith(prefix) &&
          /^[0-9a-f]{64}$/.test(name.slice(prefix.length))
        )
          await globalThis.caches.delete(name).catch(() => false)
      }
    })(),
  )
})
