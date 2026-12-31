import { describe, expect, it, vi } from 'vitest'
import { resolve } from 'node:path'
import { readTiles } from '../default-tiles'

const files = vi.hoisted(() => new Map<string, Buffer>())
vi.mock('node:fs', () => ({
  existsSync: (path: string) => files.has(path),
  readFileSync: (path: string) => files.get(path),
}))

describe('default block faces', () => {
  it('uses only bundled originals and marks missing or broken faces for the checkerboard', () => {
    const root = resolve('fixture')
    const put = (source: string, name: string, byte: number, height = 16) => {
      const png = Buffer.alloc(34, byte)
      png.writeUInt32BE(0x89504e47)
      png.writeUInt32BE(16, 16)
      png.writeUInt32BE(height, 20)
      files.set(resolve(root, source, 'assets/island/textures/block', name + '.png'), png)
      return png.toString('base64')
    }
    files.set(
      resolve(root, 'default.json'),
      Buffer.from(
        JSON.stringify({
          'island:loam': ['wall', 'top', 'base'],
          'island:cliff': 'base',
          'island:broken': 'short',
          'island:absent': 'missing',
          'island:path': '../other',
        }),
      ),
    )
    const base = put('default', 'base', 1)
    put('mc', 'wall', 2)
    put('default', 'short', 4, 15)
    const top = put('default', 'top', 5)
    expect(readTiles(root)).toEqual({
      'island:cliff': [base, base, base],
      'island:loam': ['', top, base],
      'island:broken': ['', '', ''],
      'island:absent': ['', '', ''],
    })
  })
})
