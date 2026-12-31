import type { Profile } from './art'

// Coordinates in a 64 × 64 skin. The UV origin is the top left of the front face.
function part(
  x: number,
  y: number,
  w: number,
  h: number,
  d: number,
  u: number,
  v: number,
  outerU: number,
  outerV: number,
) {
  const side = (
    du: number,
    dv: number,
    width: number,
    height: number,
    depth: number,
    rotation: string,
  ) => ({
    u: u + du,
    v: v + dv,
    outerU: outerU + du,
    outerV: outerV + dv,
    width,
    height,
    depth,
    rotation,
  })
  return {
    x,
    y,
    w,
    h,
    faces: [
      side(0, 0, w, h, d, ''),
      side(-d, 0, d, h, w, 'rotateY(-90deg)'),
      side(w, 0, d, h, w, 'rotateY(90deg)'),
      side(w + d, 0, w, h, d, 'rotateY(180deg)'),
      side(0, -d, w, d, h, 'rotateX(90deg)'),
      side(w, -d, w, d, h, 'rotateX(-90deg)'),
    ],
  }
}
export function body(model: Profile['model']) {
  const arm = model === 'slim' ? 3 : 4
  return [
    part(4, 0, 8, 8, 8, 8, 8, 40, 8),
    part(4, 8, 8, 12, 4, 20, 20, 20, 36),
    part(4 - arm, 8, arm, 12, 4, 44, 20, 44, 36),
    part(12, 8, arm, 12, 4, 36, 52, 52, 52),
    part(4, 20, 4, 12, 4, 4, 20, 4, 36),
    part(8, 20, 4, 12, 4, 20, 52, 4, 52),
  ]
}

export function validSkin(image: ImageData, model: Profile['model']) {
  if (image.width !== 64 || image.height !== 64) return false
  // Only the inner faces must be solid. Clothing and unused pixels can be transparent.
  for (const { faces } of body(model)) {
    for (const { u, v, width, height } of faces) {
      for (let y = v; y < v + height; y++)
        for (let x = u; x < u + width; x++)
          if (image.data[(y * 64 + x) * 4 + 3] !== 255) return false
    }
  }
  return true
}
