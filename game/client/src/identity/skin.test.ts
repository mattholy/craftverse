import { describe, expect, test } from 'vitest'
import { body, validSkin } from './skin'

describe.each(['classic', 'slim'] as const)('%s skin', (model) => {
  test('each texel belongs to at most one face, with equal base and clothing area', () => {
    const covered = new Set<number>()
    const image = { width: 64, height: 64, data: new Uint8ClampedArray(64 * 64 * 4) } as ImageData
    for (const { faces } of body(model)) {
      expect(faces).toHaveLength(6)
      for (const { u, v, outerU, outerV, width, height } of faces) {
        for (let y = 0; y < height; y++)
          for (let x = 0; x < width; x++) {
            const base = (v + y) * 64 + u + x
            const layer = (outerV + y) * 64 + outerU + x
            covered.add(base)
            covered.add(layer)
            image.data[base * 4 + 3] = 255
            image.data[layer * 4 + 3] = 128
          }
      }
    }
    expect(covered.size).toBe(model === 'classic' ? 3264 : 3136)
    expect(validSkin(image, model)).toBe(true)
    if (model === 'slim') expect(validSkin(image, 'classic')).toBe(false)
    for (const { faces } of body(model))
      for (const { u, v } of faces) {
        const alpha = (v * 64 + u) * 4 + 3
        image.data[alpha] = 254
        expect(validSkin(image, model)).toBe(false)
        image.data[alpha] = 255
      }
  })
})
