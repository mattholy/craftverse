import type { Play, Scene } from './generated/gpu.js'
import bundled from 'virtual:cv-default-tiles'

async function decode(png: string) {
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 16
  const ctx = canvas.getContext('2d')!
  try {
    if (!png) throw new Error()
    const image = new Image()
    image.src = 'data:image/png;base64,' + png
    await image.decode()
    ctx.drawImage(image, 0, 0)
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
  ctx.setTransform(2, 1.125, 0, 2.25, 0, 18)
  ctx.drawImage(side, 0, 0)
  ctx.setTransform(2, -1.125, 0, 2.25, 32, 36)
  ctx.drawImage(side, 0, 0)
  return 'url(' + canvas.toDataURL() + ')'
}

export async function applyDefaultTiles(scene: Scene, host: Play, signal: AbortSignal) {
  const tiles = bundled
  const cache = new Map<string, ReturnType<typeof decode>>()
  const layers = await Promise.all(
    Object.entries(tiles)
      .slice(0, 85)
      .map(async ([id, faces]) => {
        try {
          if (!Array.isArray(faces) || faces.length !== 3) return undefined
          const pixels = await Promise.all(
            faces.map((face) => {
              if (!cache.has(face)) cache.set(face, decode(face))
              return cache.get(face)!
            }),
          )
          return { id, pixels }
        } catch {
          return undefined
        }
      }),
  )
  signal.throwIfAborted()
  const ready = layers.filter((v) => v !== undefined)
  if (!ready.length) return { count: 0, icons: [] }
  const rgba = new Uint8Array(ready.length * 3072)
  ready.forEach(({ pixels }, i) => pixels.forEach((p, f) => rgba.set(p.data, 1024 * (i * 3 + f))))
  const count = scene.play_tiles(host, JSON.stringify(ready.map((r) => r.id)), rgba)
  const icons = Array.from(host.item_tiles(), (tile) => {
    const faces = ready[tile - 1]?.pixels
    return faces ? icon(faces[0]!.canvas, faces[1]!.canvas) : undefined
  })
  return { count, icons }
}
