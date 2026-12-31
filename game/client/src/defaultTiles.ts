import type { Play, Scene } from './generated/gpu.js'
import bundled from 'virtual:cv-default-tiles'

async function defaults(signal: AbortSignal): Promise<typeof bundled> {
  if (['localhost', '127.0.0.1', '[::1]'].includes(location.hostname)) {
    try {
      const reply = await fetch(import.meta.env.BASE_URL + '__cv_local_tiles.json', {
        signal,
        cache: 'no-store',
        mode: 'same-origin',
      })
      if (reply.ok && reply.headers.get('content-type')?.startsWith('application/json'))
        return await reply.json()
    } catch {
      signal.throwIfAborted()
    }
  }
  return bundled
}

async function decode(value: string) {
  const [png, tint] = value.split('#')
  const image = new Image()
  image.src = 'data:image/png;base64,' + png
  await image.decode()
  const canvas = document.createElement('canvas')
  canvas.width = canvas.height = 16
  const ctx = canvas.getContext('2d')!
  // Animated strips use their first square frame.
  ctx.drawImage(image, 0, 0)
  const frame = ctx.getImageData(0, 0, 16, 16)
  const data = frame.data
  if (tint) {
    const color = parseInt(tint, 16)
    for (let i = 0; i < data.length; i += 4) {
      for (let j = 0; j < 3; j++)
        data[i + j] = (data[i + j]! * ((color >> (16 - 8 * j)) & 255)) / 255
    }
  }
  ctx.putImageData(frame, 0, 0)
  return { data, canvas }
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
  const tiles = await defaults(signal)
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
