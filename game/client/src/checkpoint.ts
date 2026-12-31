import official from '../../content/world.json?raw'
import type { Play } from './generated/gpu.js'
import { readRecord, type Revision } from './storage'
import type { World } from './worlds'

export interface Camera {
  yaw: number
  pitch: number
  slots: number[]
  selected: number
}

export async function restore(
  host: Play,
  world: World,
  player: string,
  dir: FileSystemDirectoryHandle,
  save: Revision,
  signal: AbortSignal,
) {
  if (!save.revision) return
  try {
    if (save.recipe !== host.recipe()) throw new Error()
    let state: (Camera & { body: string }) | undefined
    for (const [key, hash] of Object.entries(save.records)) {
      if (key.startsWith('player/') && key !== player) continue
      const text = await readRecord(dir, world.id, key, hash)
      signal.throwIfAborted()
      if (key === player) state = JSON.parse(text)
      else if (key === 'realm') {
        const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
        if (!host.check_realm(world.id, official, bytes)) throw new Error()
      } else if (!host.restore_region(key, text)) throw new Error()
    }
    if (!state) {
      if (!host.restore_player(host.player())) throw new Error()
      return
    }
    validatePlayer(host, state)
    return state
  } catch {
    throw new Error('cv:worldRead')
  }
}

export function validatePlayer(host: Play, state: Camera & { body: string }) {
  if (
    Object.keys(state).some((k) => !['yaw', 'pitch', 'slots', 'selected', 'body'].includes(k)) ||
    typeof state.body !== 'string'
  )
    throw new Error('cv:worldRead')
  const { yaw, pitch, slots, selected, body } = state
  if (
    !Number.isFinite(yaw) ||
    Math.abs(yaw) > 2 * Math.PI ||
    !Number.isFinite(pitch) ||
    Math.abs(pitch) > 1.56 ||
    !Array.isArray(slots) ||
    slots.length !== 9 ||
    slots.some((v) => !Number.isInteger(v) || v < 0 || v >= 10) ||
    !Number.isInteger(selected) ||
    selected < 0 ||
    selected >= 9 ||
    !host.restore_player(body)
  )
    throw new Error()
}
