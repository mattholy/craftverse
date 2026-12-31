import { pinned } from './pins'
// TODO(CV-07): Open, import and share against the saved package lock and dimension catalog.
import official from '../../content/world.json?raw'
import type { Play } from './generated/gpu.js'
import { readRecord, type Revision } from './storage'
import type { World } from './worlds'

// Portable player payload. Absent on older saves. Slot interaction and
// item-specific limits belong to the inventory host.
export type Backpack = ({ item: string; count: number; durability?: number } | null)[]
function validPack(pack: Backpack) {
  return (
    Array.isArray(pack) &&
    pack.length <= 256 &&
    pack.every(
      (stack) =>
        stack === null ||
        (typeof stack === 'object' &&
          Object.keys(stack).every((k) => ['item', 'count', 'durability'].includes(k)) &&
          typeof stack.item === 'string' &&
          /^[a-z][a-z0-9_]{0,63}:[a-z][a-z0-9_]{0,63}$/.test(stack.item) &&
          Number.isSafeInteger(stack.count) &&
          stack.count > 0 &&
          stack.count <= 65535 &&
          (stack.durability === undefined ||
            (Number.isSafeInteger(stack.durability) &&
              stack.durability >= 0 &&
              stack.durability <= 65535))),
    )
  )
}
export interface PersonalItems {
  backpack: Backpack
  workshop: {
    chest: Backpack
    grid: Backpack
    kiln: { slots: Backpack; output: Backpack[number]; elapsed: number }
    ground: { position: number[]; stack: NonNullable<Backpack[number]> }[]
  }
}
export interface Camera extends Partial<PersonalItems> {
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
  if (pinned(save.lock).length) throw new Error('cv:dependency')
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
    Object.keys(state).some(
      (k) => !['yaw', 'pitch', 'slots', 'selected', 'backpack', 'workshop', 'body'].includes(k),
    ) ||
    (state.backpack !== undefined && !validPack(state.backpack)) ||
    (state.workshop !== undefined && state.backpack === undefined) ||
    (state.backpack !== undefined &&
      !host.restore_items(
        JSON.stringify({ backpack: state.backpack, workshop: state.workshop }),
      )) ||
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
