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
      if (key.startsWith('panel_')) {
        // A broken optional sheet must not blank the other panels or disable the pack.
        const image = new Image()
        image.src = 'data:image/png;base64,' + png
        try {
          await image.decode()
        } catch {
          continue
        }
      }
      root.style.setProperty('--pack-' + key, imageUrl(png))
    }
    root.dataset.localPack = ''
    return pack
  } catch {
    // Static builds and offline sessions use the active game's palette.
    return
  }
}

export function panelTexture(key: 'crafting' | 'storage' | 'processing' | 'progress' | 'flame') {
  const root = document.documentElement
  return (
    root.hasAttribute('data-local-pack') && !!root.style.getPropertyValue('--pack-panel_' + key)
  )
}

export async function decode({ png, uv, tint }: Face, size = 16) {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = size
  const ctx = canvas.getContext('2d')!
  try {
    if (!png) throw new Error()
    const image = new Image()
    image.src = 'data:image/png;base64,' + png
    await image.decode()
    ctx.imageSmoothingEnabled = false
    // Select a face from an entity atlas, or frame zero of a vertical strip.
    if (uv) ctx.drawImage(image, ...uv, 0, 0, 16, 16)
    else
      ctx.drawImage(image, 0, 0, image.width, Math.min(image.width, image.height), 0, 0, size, size)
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
  return { data: ctx.getImageData(0, 0, size, size).data, canvas }
}

export async function spriteIcon(png: string, overlay?: Face) {
  if (!overlay) return imageUrl(png)
  const [base, top] = await Promise.all([decode({ png }), decode(overlay)])
  base.canvas.getContext('2d')!.drawImage(top.canvas, 0, 0)
  return 'url(' + base.canvas.toDataURL() + ')'
}

type Box = [number, number, number, number, number, number]
type Preview = [cross: boolean, parts: Box[]]

// Project the same boxes that the host uses for placement and ray casts.
// Paint from the far corner towards the eye, cropping UVs in block space.
export function icon(
  side: HTMLCanvasElement,
  top: HTMLCanvasElement,
  preview?: Preview,
  front = side,
) {
  if (preview?.[0]) return 'url(' + side.toDataURL() + ')'
  const canvas = document.createElement('canvas')
  canvas.width = 64
  canvas.height = 72
  const ctx = canvas.getContext('2d')!
  ctx.imageSmoothingEnabled = false
  const parts: Box[] = preview?.[1] ?? [[0, 0, 0, 16, 16, 16]]
  const depth = ([x, y, z, r, t, s]: Box) => x + y + z + r + t + s
  for (const [x, y, z, r, t, s] of parts.slice().sort((a, b) => depth(a) - depth(b))) {
    ctx.filter = 'none'
    ctx.setTransform(2, 1.125, -2, 1.125, 32, (16 - t) * 2.25)
    ctx.drawImage(top, x, z, r - x, s - z, x, z, r - x, s - z)
    ctx.filter = 'brightness(80%)'
    ctx.setTransform(2, 1.125, 0, 2.25, 32 - s * 2, s * 1.125)
    ctx.drawImage(front, x, 16 - t, r - x, t - y, x, 16 - t, r - x, t - y)
    ctx.filter = 'brightness(62%)'
    ctx.setTransform(2, -1.125, 0, 2.25, r * 2, 18 + r * 1.125)
    ctx.drawImage(side, 16 - s, 16 - t, s - z, t - y, 16 - s, 16 - t, s - z, t - y)
  }
  return 'url(' + canvas.toDataURL() + ')'
}

export async function applyDefaultTiles(scene: Scene, host: Play, signal: AbortSignal) {
  const pack = await loadDefaultPack()
  const icons: Record<string, string> = {}
  const directory: string[] = JSON.parse(host.directory())
  const previews: Record<string, Preview> = JSON.parse(host.command(host.epoch(), '"model_parts"'))
  const colors = host.colors()
  const swatch = document.createElement('canvas')
  swatch.width = swatch.height = 16
  const ctx = swatch.getContext('2d')!
  const fallback = new Map<string, string>()
  directory.forEach((id, i) => {
    const shape = previews[id]
    if (!shape || pack?.items[id]) return
    const color = '#' + colors[i]!.toString(16).padStart(6, '0')
    const key = color + JSON.stringify(shape)
    if (!fallback.has(key)) {
      ctx.fillStyle = color
      ctx.fillRect(0, 0, 16, 16)
      fallback.set(key, icon(swatch, swatch, shape))
    }
    icons[id] = fallback.get(key)!
  })
  if (!pack) return { count: 0, icons }
  if (pack.celestial?.length === 9) {
    const sky = new Uint8Array((9 * 32 * 32 + (pack.clouds ? 256 * 256 : 0)) * 4)
    const faces = await Promise.all(pack.celestial.map((png) => decode({ png }, 32)))
    if (pack.clouds) sky.set((await decode({ png: pack.clouds }, 256)).data, 9 * 4096)
    signal.throwIfAborted()
    faces.forEach(({ data }, i) => sky.set(data, i * 4096))
    scene.play_sky(sky)
  }
  const cache = new Map<string, ReturnType<typeof decode>>()
  // Every GPU row holds three images. Oriented models share the top
  // with the underside, leaving the third image for the selected front.
  const rows = [
    ...Object.entries(pack.blocks).map(([id, faces]) => ({ id, faces })),
    ...(pack.stateFaces ?? []).map(({ state, faces }) => ({ id: { state }, faces })),
    ...(pack.oriented ?? []).map(({ state, rotation, front }) => ({
      id: { state, rotation },
      faces: [...pack.blocks[state.id]!.slice(0, 2), front],
    })),
  ]
  const ready = await Promise.all(
    rows.slice(0, 1365).map(async ({ id, faces }) => {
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
  for (const [id, ref] of Object.entries(pack.items)) {
    if (!ref.includes(':')) icons[id] = await spriteIcon(ref, pack.itemOverlays?.[id])
  }
  signal.throwIfAborted()
  host.item_tiles().forEach((tile, i) => {
    const block = ready[tile - 1]
    const id = directory[i]!
    if (block && (!pack.items[id] || pack.items[id]!.includes(':'))) {
      icons[id] = icon(
        block.pixels[0]!.canvas,
        block.pixels[1]!.canvas,
        previews[id],
        typeof block.id !== 'string' && 'rotation' in block.id
          ? block.pixels[2]!.canvas
          : undefined,
      )
    }
  })
  return { count, icons }
}
