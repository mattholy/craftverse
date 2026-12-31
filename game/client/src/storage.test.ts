import { it, expect, vi, afterEach } from 'vitest'
import { fileName, manifest, empty, commit, openSave, readRecord } from './storage'
const world = {
  id: crypto.randomUUID(),
  name: 'Test',
  seed: '42',
  mode: 'creative' as const,
  night: false,
}
const head = fileName(world.id)
afterEach(() => vi.unstubAllGlobals())
function disk() {
  const files = new Map([[head, manifest(world)]])
  let fail = ''
  vi.stubGlobal('navigator', { locks: { request: (_: string, run: () => unknown) => run() } })
  const dir = {
    removeEntry: async (name: string) => files.delete(name),
    getFileHandle: async (name: string, options?: { create: boolean }) => {
      if (!options?.create && !files.has(name)) throw new DOMException('', 'NotFoundError')
      return {
        getFile: async () => new Blob([files.get(name)!]),
        createWritable: async () => {
          let next = ''
          return {
            write: async (text: string) => {
              next = text
            },
            abort: async () => {},
            close: async () => {
              if (fail && name.endsWith(fail)) throw new Error('interrupted')
              files.set(name, next)
            },
          }
        },
      }
    },
  } as unknown as FileSystemDirectoryHandle
  const save = async (value: string) =>
    commit({
      world,
      dir,
      base: await openSave(dir, world),
      recipe: '1',
      changes: { 'surface/0/0': value },
    })
  return { dir, files, save, interrupt: (point: string) => (fail = point) }
}
it.each(['.dat', '.pending', '.json'])(
  'keeps a complete head on interruption at %s',
  async (point) => {
    const { dir, save, interrupt } = disk()
    expect(await openSave(dir, world)).toEqual(empty())
    const base = await save('before')
    interrupt(point)
    await expect(save('after')).rejects.toThrow()
    const restart = await openSave(dir, world)
    expect(restart).toEqual(base)
    expect(await readRecord(dir, world.id, 'surface/0/0', restart.records['surface/0/0']!)).toBe(
      'before',
    )
    interrupt('')
    expect((await save('after')).revision).toBe(2)
  },
)

it('leaves the committed generation intact when quota runs out', async () => {
  const { dir, save } = disk()
  const before = await save('before')
  Object.assign(navigator, {
    storage: {
      estimate: async () => ({ quota: 100, usage: 100 }),
      persisted: async () => false,
      persist: async () => false,
    },
  })
  const { persist } = await import('./quota')
  expect(await persist()).toBe(false)
  await expect(save('after')).rejects.toMatchObject({ name: 'QuotaExceededError' })
  expect(await openSave(dir, world)).toEqual(before)
})
