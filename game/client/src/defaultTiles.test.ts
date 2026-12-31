import { describe, expect, it, vi } from 'vitest'
import { resolve } from 'node:path'
import { readTiles } from '../default-tiles'

const files = vi.hoisted(() => new Map<string, Buffer>())
vi.mock('node:fs', () => ({
  existsSync: (path: string) => files.has(path),
  readFileSync: (path: string) => files.get(path),
}))

describe('default block faces', () => {
  it('prefers each original face, excludes local files from builds and skips incomplete sets', () => {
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
          'island:loam': ['wall', 'top#234567', 'base'],
          'island:cliff': 'base',
          'island:broken': 'short',
          'island:absent': 'missing',
          'island:path': '../other',
        }),
      ),
    )
    const base = put('default', 'base', 1)
    const wall = put('mc', 'wall', 2)
    const top = put('mc', 'top', 3, 128)
    put('mc', 'short', 4, 15)
    const cliff = { 'island:cliff': [base, base, base] }
    expect(readTiles(root, false)).toEqual(cliff)
    expect(readTiles(root, true)).toEqual({
      ...cliff,
      'island:loam': [wall, top + '#234567', base],
    })
    const painted = put('default', 'top', 5)
    expect(readTiles(root, true)['island:loam']).toEqual([wall, painted, base])
    expect(readTiles(root, false)).toEqual(cliff)
    const side = put('default', 'wall', 6)
    expect(readTiles(root, false)['island:loam']).toEqual([side, painted, base])
  })
})
