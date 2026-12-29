// A static pixel-art backdrop. Keep it independent of the engine renderer.
export function draw(canvas: HTMLCanvasElement) {
  const ctx = canvas.getContext('2d')!
  const w = canvas.width,
    h = canvas.height
  const unit = Math.max(1, Math.round(h / 180))
  const sky = ctx.createLinearGradient(0, 0, 0, h)
  sky.addColorStop(0, '#435784')
  sky.addColorStop(0.28, '#ee9580')
  sky.addColorStop(0.58, '#ffd787')
  sky.addColorStop(1, '#523d68')
  ctx.fillStyle = sky
  ctx.fillRect(0, 0, w, h)
  function rect(color: string, x: number, y: number, width: number, height: number) {
    ctx.fillStyle = color
    ctx.fillRect(Math.round(x / unit) * unit, Math.round(y / unit) * unit, width, height)
  }
  let seed = 13
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647
  const sun = w * 0.74
  for (let i = 0; i < 52; i++) {
    rect('#ffe6ae88', random() * w, random() * h * 0.3, unit, unit)
  }
  for (let i = 0; i < 24; i++) {
    const x = random() * w,
      y = h * (0.08 + random() * 0.36)
    rect('#ffc7a249', x, y, unit * 23, unit * 2)
    rect('#ffc7a249', x + unit * 9, y - unit * 2, unit * 9, unit * 2)
  }
  ctx.shadowBlur = unit * 15
  ctx.shadowColor = '#fffda4'
  rect('#fff6bb', sun - 11 * unit, h * 0.32, 22 * unit, 22 * unit)
  ctx.shadowBlur = 0
  for (const [layer, color] of [
    '#bd737b',
    '#945e77',
    '#594e72',
    '#34415c',
    '#192f42',
    '#102330',
  ].entries()) {
    const step = unit * (layer + 2)
    for (let x = 0; x < w; x += step) {
      const ridge = Math.abs(x / w - 0.73)
      const y =
        h *
        (0.56 +
          layer * 0.077 -
          ridge * 0.32 +
          0.036 * Math.sin((x / h) * 13 + layer * 5) +
          0.029 * Math.cos((x / h) * 24 + layer) +
          0.025 * random())
      rect(color, x, y, step, h)
      if (layer >= 3 && random() < 0.55) {
        const size = unit * (layer - 2) * (1 + Math.floor(random() * 3))
        rect(color, x, y - size * 5, unit, size * 6)
        for (let branch = 1; branch <= 4; branch++) {
          rect(color, x - unit * branch, y - size * (6 - branch), unit * (2 * branch + 1), size)
        }
      }
    }
  }
}
