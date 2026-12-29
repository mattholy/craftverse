import { height, missing, width, type Horizon } from './horizon'

const W = 1028,
  H = 440,
  scale = 4
const clamp = (n: number) => Math.min(1, Math.max(0, n))
const project = (row: number, y: number) => Math.floor(205 + row * 1.06 - y * 0.098)

// Front-to-back height field. A column's skyline clips the rows behind it.
// Retain the source sample per pixel for pointer inspection.
export class Relief {
  private ctx: CanvasRenderingContext2D
  private sky: ImageData
  private source = new Int32Array(W * H)
  constructor(canvas: HTMLCanvasElement) {
    canvas.width = W
    canvas.height = H
    const ctx = canvas.getContext('2d')!
    this.ctx = ctx
    const sky = ctx.createLinearGradient(0, 0, 0, H)
    sky.addColorStop(0, '#51628a')
    sky.addColorStop(0.26, '#de9184')
    sky.addColorStop(0.48, '#ffdb9f')
    sky.addColorStop(1, '#383451')
    ctx.fillStyle = sky
    ctx.fillRect(0, 0, W, H)
    const glow = ctx.createRadialGradient(803, 116, 28, 803, 116, 170)
    glow.addColorStop(0, '#ffda83bb')
    glow.addColorStop(1, '#ffac7100')
    ctx.fillStyle = glow
    ctx.fillRect(0, 0, W, H)
    ctx.fillStyle = '#fff0b9'
    for (let k = -8; k <= 8; k++) {
      const extent = Math.round(Math.sqrt(70 - k * k)) * 4
      ctx.fillRect(804 - extent, 112 + k * 4, extent * 2, 4)
    }
    this.sky = ctx.getImageData(0, 0, W, H)
  }
  inspect(x: number, y: number) {
    return this.source[Math.floor(y * H) * W + Math.floor(x * W)] ?? -1
  }
  draw(h: Horizon) {
    const frame = this.ctx.createImageData(W, H)
    frame.data.set(this.sky.data)
    const pixels = new Uint32Array(frame.data.buffer)
    const field = h.samples
    this.source.fill(-1)
    const skyline = new Int32Array(width).fill(H)
    for (let row = width - 1; row >= 0; row--) {
      const haze = 0.48 * (1 - row / width) ** 2
      for (let col = 0; col < width; col++) {
        const index = row * width + col
        const code = field[index]!
        if (code === missing) continue
        const y = height(code),
          top = Math.max(0, project(row, y))
        const bottom = skyline[col]!
        if (top >= bottom) continue
        const read = (i: number) =>
          field[i] === undefined || field[i] === missing ? y : height(field[i]!)
        const dx = (col > 0 ? read(index - 1) : y) - (col < width - 1 ? read(index + 1) : y)
        const dz = read(index + width) - read(index - width)
        const light = clamp(0.45 + dx / 54 + dz / 90)
        const rock = clamp((y - 510) / 650)
        const snow = code & 0x20000 ? 1 : 0
        const river = !!(code & 0x10000)
        const fog = haze * (1 - 0.5 * snow)
        const channel = (a: number, b: number, c: number, air: number, water: number) => {
          const base = river ? water : (a + (b - a) * rock) * (1 - snow) + c * snow
          const brightness = river ? 0.98 : 0.56 + light * 0.55
          return Math.min(255, Math.round(base * brightness * (1 - fog) + air * fog))
        }
        const r = channel(47 + light * 61, 155, 255, 247, 90)
        const g = channel(95 + light * 43, 125, 237, 178, 169)
        const b = channel(91, 137, 223, 170, 181)
        const color = 0xff000000 | (b << 16) | (g << 8) | r
        for (let line = top; line < bottom; line++) {
          const offset = line * W + col * scale
          pixels.fill(color, offset, offset + scale)
          this.source.fill(index, offset, offset + scale)
        }
        skyline[col] = top
      }
    }
    this.ctx.putImageData(frame, 0, 0)
    if (h.peak >= 0) {
      const peak = height(field[h.peak]!)
      if (peak < 1600) return
      const x = (h.peak % width) * scale + 2
      const y = project(Math.floor(h.peak / width), peak)
      const ctx = this.ctx
      ctx.fillStyle = '#182737'
      ctx.fillRect(x - 1, y - 24, 2, 22)
      ctx.fillRect(x - 49, y - 50, 98, 28)
      ctx.fillStyle = '#ffdd92'
      ctx.fillRect(x - 3, y - 3, 6, 6)
      ctx.font = 'bold 16px monospace'
      ctx.textAlign = 'center'
      ctx.fillText(peak.toLocaleString('en-US') + ' m', x, y - 30)
    }
  }
}
