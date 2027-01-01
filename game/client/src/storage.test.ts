import { it, expect, vi, afterEach } from 'vitest'
import { fileName, manifest, empty, commit, openSave, readRecord, parseSave } from './storage'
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
        getFile: async () => new File([files.get(name)!], name),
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

it('migrates v1 on first successful save and restores a verified point as a new head', async () => {
  const { dir, files, save, interrupt } = disk()
  const { history, rollback, retention } = await import('./storage')
  interrupt('.json')
  await expect(save('failed')).rejects.toThrow()
  expect(files.get(head)).toBe(manifest(world))
  interrupt('')
  const first = await save('first')
  await rollback(dir, world, 0)
  expect((await openSave(dir, world)).records).toEqual({})
  await save('third')
  await rollback(dir, world, 1)
  expect((await openSave(dir, world)).records).toEqual(first.records)
  await save('five')
  expect((await history(dir, world, await openSave(dir, world))).length).toBe(retention)
  expect([...files.keys()].filter((n) => n.includes('.rev-'))).toHaveLength(retention)
})

it('requires a character key for every personal record', () => {
  const read = (key: string) =>
    parseSave(
      manifest(world, {
        revision: 1,
        recipe: 'recipe',
        records: { [key]: 'a'.repeat(64) },
      }),
      world,
    )
  expect(() => read('player/local')).toThrow('cv:worldRead')
  expect(() => read('player/' + 'A'.repeat(43))).not.toThrow()
  expect(() => read('surface/-3/2/aerie:world:reef')).not.toThrow()
  expect(() => read('surface/-3/2/aerie:reef')).toThrow('cv:worldRead')
  expect(() => read('surface/-3/2/aerie:block:reef')).toThrow('cv:worldRead')
})
