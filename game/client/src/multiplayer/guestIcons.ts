import { decode, icon, loadDefaultPack, spriteIcon } from '../defaultTiles'

let cached: Promise<Record<string, string>> | undefined
export function guestIcons() {
  return (cached ??= load())
}

// Only the local client can supply textures. Never treat a peer's item ID as
// an asset URL. The multiplayer renderer has no local Play or Scene instance.
async function load() {
  const pack = await loadDefaultPack()
  const icons: Record<string, string> = {}
  if (!pack) return icons
  const cache = new Map<string, ReturnType<typeof decode>>()
  function pixels(face: Parameters<typeof decode>[0]) {
    const key = JSON.stringify(face)
    if (!cache.has(key)) cache.set(key, decode(face))
    return cache.get(key)!
  }
  await Promise.all(
    Object.entries(pack.items).map(async ([id, ref]) => {
      if (!ref.includes(':')) {
        icons[id] = await spriteIcon(ref, pack.itemOverlays?.[id])
        return
      }
      const block = ref.replace(':block/', ':block:')
      const faces = pack.blocks[block]
      if (!faces?.[0] || !faces[1]) return
      const front = pack.oriented?.find(
        ({ state }) => state.id === block && state.properties.lit === 'false',
      )?.front
      const [wall, top, face] = await Promise.all([
        pixels(faces[0]),
        pixels(faces[1]),
        front && pixels(front),
      ])
      icons[id] = icon(wall.canvas, top.canvas, undefined, face?.canvas)
    }),
  )
  return icons
}
