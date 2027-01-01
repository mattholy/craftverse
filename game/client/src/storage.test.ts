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
  let now = 100000000
  const times = new Map<string, number>()
  const files = new Map([[head, manifest(world)]])
  let fail = ''
  vi.stubGlobal('navigator', { locks: { request: (_: string, run: () => unknown) => run() } })
  const dir = {
    keys: () => files.keys(),
    removeEntry: async (name: string) => files.delete(name),
    getFileHandle: async (name: string, options?: { create: boolean }) => {
      if (!options?.create && !files.has(name)) throw new DOMException('', 'NotFoundError')
      return {
        getFile: async () =>
          new File([files.get(name)!], name, { lastModified: times.get(name) ?? now }),
        createWritable: async () => {
          let next = ''
          return {
            write: async (text: string) => {
              next = text
            },
            abort: async () => {},
            close: async () => {
              if (fail && name.endsWith(fail)) throw new Error('interrupted')
              times.set(name, now)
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
  return {
    dir,
    files,
    save,
    advance: (minutes: number) => {
      now += minutes * 60000
    },
    interrupt: (point: string) => (fail = point),
  }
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

it('keeps three spaced snapshots across autosaves, long pauses and interrupted publication', async () => {
  const { dir, files, save, interrupt, advance } = disk()
  const { history, rollback } = await import('./storage')
  const points = async () => history(dir, world, await openSave(dir, world))
  const list = async () => (await points()).map((p) => p.save.revision)
  const first = await save('first')
  advance(29)
  await save('second')
  advance(1)
  await save('third')
  expect(await list()).toEqual([1])
  await save('fourth')
  expect(await list()).toEqual([3, 1])
  advance(30)
  await save('fifth')
  await save('sixth')
  expect(await list()).toEqual([5, 3, 1])
  advance(24 * 60)
  await save('next day')
  expect(await list()).toEqual([5, 3, 1])
  interrupt('.json')
  await expect(save('failed')).rejects.toThrow()
  expect(await list()).toEqual([5, 3, 1])
  expect(await readRecord(dir, world.id, 'surface/0/0', first.records['surface/0/0']!)).toBe(
    'first',
  )
  interrupt('')
  await save('eighth')
  expect(await list()).toEqual([7, 5, 3])
  expect([...files.keys()].filter((n) => n.endsWith('.dat'))).toHaveLength(4)
  expect([...files.keys()].filter((n) => n.includes('.rev-'))).toHaveLength(3)
  await expect(rollback(dir, world, 1)).rejects.toThrow()
  await rollback(dir, world, 3)
  const restored = await openSave(dir, world)
  expect(await readRecord(dir, world.id, 'surface/0/0', restored.records['surface/0/0']!)).toBe(
    'third',
  )
  expect(await list()).toEqual([7, 5, 3])
})
it('reads older snapshots across gaps without hiding valid ones when a file is damaged', async () => {
  const { dir, save, files, advance } = disk()
  const { history } = await import('./storage')
  for (let i = 0; i < 4; i++) {
    await save(String(i))
    advance(30)
  }
  files.set(head + '.rev-2', 'broken')
  const current = await save('latest')
  expect((await history(dir, world, current)).map((p) => p.save.revision)).toEqual([4, 3, 1])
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

it('keeps old snapshots readable after a rename and requires mode conversion for rollback', async () => {
  const { dir, save, files, interrupt } = disk()
  const { publishRevision, history, rollback } = await import('./storage')
  const before = await save('before')
  const renamed = { ...world, name: 'New name', mode: 'survival' as const }
  const changed = { ...before, revision: before.revision + 1 }
  const next = manifest(renamed, changed)
  interrupt('.json')
  await expect(publishRevision(dir, world, before, next, renamed)).rejects.toThrow()
  expect(await openSave(dir, world)).toEqual(before)
  interrupt('')
  await publishRevision(dir, world, before, next, renamed)
  expect(await openSave(dir, renamed)).toEqual(changed)
  const points = await history(dir, renamed, changed)
  expect(points[0]?.world).toEqual(world)
  const backup = head + '.rev-1'
  const original = files.get(backup)!
  files.set(backup, original.replace('"seed":"42"', '"seed":"41"'))
  expect(await history(dir, renamed, changed)).toEqual([])
  files.set(backup, original)
  await expect(rollback(dir, renamed, 1)).rejects.toThrow('cv:worldRead')
  expect(await openSave(dir, renamed)).toEqual(changed)
  const convert = vi.fn(async (_from, old) => old)
  await rollback(dir, renamed, 1, convert)
  expect(convert).toHaveBeenCalledWith(world, before)
  expect(await openSave(dir, renamed)).toEqual({ ...changed, revision: changed.revision + 1 })
})
