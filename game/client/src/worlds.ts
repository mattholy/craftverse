import { catalog } from './catalog'
export interface World {
  id: string
  name: string
  seed: string
  mode: 'creative' | 'survival'
  peak?: boolean
  night: boolean
  folder?: FileSystemDirectoryHandle
}
export const pick = (
  window as Window & {
    showDirectoryPicker?: (options: { mode: 'readwrite' }) => Promise<FileSystemDirectoryHandle>
  }
).showDirectoryPicker?.bind(window)
export function validSeed(value: string) {
  return /^\d{1,20}$/.test(value) && BigInt(value) <= 0xffffffffffffffffn
}
export async function root(world: World) {
  if (!world.folder) return navigator.storage.getDirectory()
  const folder = world.folder as FileSystemDirectoryHandle & {
    requestPermission?: (o: { mode: 'readwrite' }) => Promise<string>
  }
  if (
    folder.requestPermission &&
    (await folder.requestPermission({ mode: 'readwrite' })) !== 'granted'
  )
    throw new Error('cv:worldRead')
  return folder
}
export function manifest({ id, name, seed, mode, night, peak }: World) {
  return JSON.stringify({ version: 1, id, name, seed, mode, night, peak })
}
export async function create(world: World) {
  const folder = await root(world)
  const file = 'craftverse-' + world.id + '.json'
  const handle = await folder.getFileHandle(file, { create: true })
  try {
    const writer = await handle.createWritable()
    await writer.write(manifest(world))
    await writer.close()
    // IDB add is exclusive even if two tabs submit the same normalized name.
    await catalog('worlds', 'readwrite', (store) =>
      store.add(world, world.name.normalize('NFKC').toLowerCase()),
    )
  } catch (e) {
    await folder.removeEntry(file).catch(() => {})
    throw e
  }
}
export async function readWorld(world: World) {
  try {
    const dir = await root(world)
    const handle = await dir.getFileHandle('craftverse-' + world.id + '.json')
    const file = await handle.getFile()
    if (!validSeed(world.seed) || file.size > 2048 || (await file.text()) !== manifest(world))
      throw new Error()
  } catch {
    throw new Error('cv:worldRead')
  }
}
