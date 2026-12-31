import { base64url } from 'jose'
export interface Profile {
  name: string
  avatar: string
  skin: string
  model: 'classic' | 'slim'
  revision: number
}
const size = 64
export function pixels(data: string) {
  const raw = base64url.decode(data)
  if (raw.length !== size * size * 4 || base64url.encode(raw) !== data) throw new Error()
  return new ImageData(new Uint8ClampedArray(raw), size)
}
function render(paint: (ctx: CanvasRenderingContext2D) => void) {
  const el = document.createElement('canvas')
  el.width = el.height = size
  const ctx = el.getContext('2d')!
  paint(ctx)
  return base64url.encode(new Uint8Array(ctx.getImageData(0, 0, size, size).data.buffer))
}
export async function image(file: File) {
  if (file.size > 131072 || file.size < 24) throw new Error()
  const header = new DataView(await file.slice(0, 24).arrayBuffer())
  if (
    header.getBigUint64(0) !== 0x89504e470d0a1a0an ||
    header.getUint32(12) !== 0x49484452 ||
    header.getUint32(16) !== size ||
    header.getUint32(20) !== size
  )
    throw new Error()
  const bitmap = await createImageBitmap(file)
  try {
    if (bitmap.width !== size || bitmap.height !== size) throw new Error()
    return render((ctx) => ctx.drawImage(bitmap, 0, 0))
  } finally {
    bitmap.close()
  }
}
export function preset(kind: 'avatar' | 'skin', blue: boolean, legacy = false) {
  const coat = blue ? '#388ba6' : '#bc5154'
  const shade = blue ? '#256079' : '#783950'
  return render((ctx) => {
    function box(color: string, x: number, y: number, w: number, h: number) {
      ctx.fillStyle = color
      ctx.fillRect(x, y, w, h)
    }
    if (legacy || kind === 'avatar') box('#172c43', 0, 0, 64, 64)
    else {
      box('#172c43', 0, 16, 16, 16)
      box('#172c43', 16, 48, 16, 16)
    }
    if (kind === 'avatar') ctx.scale(8, 8)
    else {
      box('#ffbe83', 0, 0, 32, 16)
      box(coat, 16, 16, 24, 16)
      box(shade, 16, 28, 24, 4)
      box('#ffd57c', 23, 21, 2, 4)
      for (const [x, y] of [
        [40, 16],
        [32, 48],
      ] as const) {
        box(coat, x, y, 16, 12)
        box('#ffbe83', x, y + 12, 16, 4)
      }
      ctx.translate(8, 8)
    }
    box('#ffbe83', 0, 0, 8, 8)
    box('#523449', 0, 0, 8, 3)
    box('#523449', 0, 3, 1, 2)
    box('#523449', 7, 3, 1, 2)
    box(coat, 0, 0, 8, 2)
    box('#ffd57c', 5, 1, 2, 1)
    for (const x of [2, 5]) box('#172c43', x, 4, 1, 1)
    box('#a45148', 3, 6, 2, 1)
  })
}
