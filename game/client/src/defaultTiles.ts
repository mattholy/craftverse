import type { Play, Scene } from './generated/gpu.js'
import type { readPack } from '../default-tiles'
type Pack = NonNullable<ReturnType<typeof readPack>>
type Face = { png: string; tint?: string; uv?: [number, number, number, number] }

const imageUrl = (png: string) => 'url(data:image/png;base64,' + png + ')'
let request: Promise<Pack | undefined> | undefined
export function loadDefaultPack() {
  return (request ??= load())
}
async function load(): Promise<Pack | undefined> {
  if (!['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) return
  try {
    const response = await fetch(import.meta.env.BASE_URL + '__cv_local_pack.json', {
      cache: 'no-store',
    })
    if (!response.ok || !response.headers.get('content-type')?.includes('application/json')) return
    const pack: Pack | null = await response.json()
    if (!pack) return
    const root = document.documentElement
    for (const [key, png] of Object.entries(pack.gui)) {
      root.style.setProperty('--pack-' + key, imageUrl(png))
    }
    root.dataset.localPack = ''
    return pack
  } catch {
    // Static builds and offline sessions use the active game's palette.
    return
  }
}

async function decode({ png, uv, tint }: Face) {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 16
  const ctx = canvas.getContext('2d')!
  try {
    if (!png) throw new Error()
    const image = new Image()
    image.src = 'data:image/png;base64,' + png
    await image.decode()
    ctx.imageSmoothingEnabled = false
    // Select a face from an entity atlas, or frame zero of a vertical strip.
    if (uv) ctx.drawImage(image, ...uv, 0, 0, 16, 16)
    else ctx.drawImage(image, 0, 0)
    // Apply the pack's foliage, grass and water colors to the in-memory preview only.
    if (tint && /^#[0-9a-f]{6}$/i.test(tint)) {
      ctx.globalCompositeOperation = 'multiply'
      ctx.fillStyle = tint
      ctx.fillRect(0, 0, 16, 16)
      ctx.globalCompositeOperation = 'destination-in'
      ctx.drawImage(image, 0, 0)
    }
  } catch {
    ctx.fillStyle = '#231536'
    ctx.fillRect(0, 0, 16, 16)
    ctx.fillStyle = '#ff4eb4'
    ctx.fillRect(0, 0, 8, 8)
    ctx.fillRect(8, 8, 8, 8)
  }
  return { data: ctx.getImageData(0, 0, 16, 16).data, canvas }
}

// Project the same three visible faces onto the hotbar's hexagonal silhouette.
function icon(side: HTMLCanvasElement, top: HTMLCanvasElement) {
  const canvas = document.createElement('canvas')
  canvas.width = 64
  canvas.height = 72
  const ctx = canvas.getContext('2d')!
  ctx.imageSmoothingEnabled = false
  ctx.setTransform(2, 1.125, -2, 1.125, 32, 0)
  ctx.drawImage(top, 0, 0)
  ctx.filter = 'brightness(80%)'
  ctx.setTransform(2, 1.125, 0, 2.25, 0, 18)
  ctx.drawImage(side, 0, 0)
  ctx.filter = 'brightness(62%)'
  ctx.setTransform(2, -1.125, 0, 2.25, 32, 36)
  ctx.drawImage(side, 0, 0)
  return 'url(' + canvas.toDataURL() + ')'
}

export async function applyDefaultTiles(scene: Scene, host: Play, signal: AbortSignal) {
  const pack = await loadDefaultPack()
  const icons: Record<string, string> = {}
  if (!pack) return { count: 0, icons }
  const cache = new Map<string, ReturnType<typeof decode>>()
  const ready = await Promise.all(
    Object.entries(pack.blocks)
      .slice(0, 1024)
      .map(async ([id, faces]) => {
        const pixels = await Promise.all(
          faces.map((face) => {
            const key = JSON.stringify(face)
            if (!cache.has(key)) cache.set(key, decode(face))
            return cache.get(key)!
          }),
        )
        return { id, pixels }
      }),
  )
  signal.throwIfAborted()
  const rgba = new Uint8Array(ready.length * 3072)
  ready.forEach(({ pixels }, i) => pixels.forEach((p, f) => rgba.set(p.data, 1024 * (i * 3 + f))))
  const count = scene.play_tiles(host, JSON.stringify(ready.map((r) => r.id)), rgba)
  const cubes = new Map(
    ready.map(({ id, pixels }) => [
      id.replace(':', ':block/'),
      icon(pixels[0]!.canvas, pixels[1]!.canvas),
    ]),
  )
  for (const [id, ref] of Object.entries(pack.items)) {
    const image = ref.includes(':') ? cubes.get(ref) : imageUrl(ref)
    if (image) icons[id] = image
  }
  // An add-on item can also place a block with an existing texture.
  const directory: string[] = JSON.parse(host.directory())
  host.item_tiles().forEach((tile, i) => {
    const block = ready[tile - 1]
    if (block) icons[directory[i]!] ??= cubes.get(block.id.replace(':', ':block/'))!
  })
  return { count, icons }
}
