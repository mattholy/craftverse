import type { Scene } from './generated/gpu.js'
import { pixels, type Profile } from './identity/art'
import { body } from './identity/skin'

// One instance per face. The inventory preview and in-world model share
// the same arm width, inner UVs and outer clothing layer.
export function installAvatar(scene: Scene, profile: Profile) {
  const faces: number[] = []
  body(profile.model).forEach(({ x, y, w, h, faces: sides }, part) => {
    sides.forEach(({ width, height, depth, u, v, outerU, outerV }, side) => {
      faces.push(
        x + w / 2 - 8,
        32 - y - h / 2,
        part,
        side,
        width,
        height,
        depth,
        0,
        u,
        v,
        outerU,
        outerV,
      )
    })
  })
  scene.avatar(new Float32Array(faces), new Uint8Array(pixels(profile.skin).data.buffer))
}
