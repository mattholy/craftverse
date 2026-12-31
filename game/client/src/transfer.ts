import { manifest, readRecord, type Revision } from './storage'
import type { World } from './worlds'

function frame(value: string) {
  const body = new TextEncoder().encode(value)
  const bytes = new Uint8Array(body.length + 4)
  new DataView(bytes.buffer).setUint32(0, body.length)
  bytes.set(body, 4)
  return bytes
}
export async function* frames(dir: FileSystemDirectoryHandle, world: World, save: Revision) {
  yield frame(
    JSON.stringify({
      format: 'CVWORLD/1',
      mode: 'migration',
      head: manifest(world, save.revision ? save : undefined),
    }),
  )
  for (const [key, hash] of Object.entries(save.records))
    yield frame(await readRecord(dir, world.id, key, hash))
}

export async function rescue(dir: FileSystemDirectoryHandle, world: World, save: Revision) {
  const parts: Uint8Array<ArrayBuffer>[] = []
  for await (const part of frames(dir, world, save)) parts.push(part)
  const link = document.createElement('a')
  link.href = URL.createObjectURL(new Blob(parts))
  link.download = world.id + '.cvworld'
  link.click()
  window.setTimeout(() => URL.revokeObjectURL(link.href), 60000)
}
