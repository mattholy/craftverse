import type { Play } from './generated/gpu.js'
import { contentName } from './contentId'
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
          contentName(stack.item, 'item') !== undefined &&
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
    life?: {
      xp: number
      claimed: boolean
      head?: Backpack[number]
      gear: Backpack[number]
      legs?: Backpack[number]
      feet?: Backpack[number]
      offhand?: Backpack[number]
      effects: Record<string, { remaining: number; layers: number }>
    }
    cursor?: Backpack[number]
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
  const migration: Record<string, string> = {}
  if (!save.revision) return { migration }
  const legacy = save.lock === undefined
  try {
    const initial = host.items()
    const spawn = host.player()
    let playerData: string | undefined
    for (const [key, hash] of Object.entries(save.records)) {
      const text = await readRecord(dir, world.id, key, hash)
      signal.throwIfAborted()
      if (key === player) playerData = text
      else if (key.startsWith('player/')) {
        const state = validatePlayer(host, JSON.parse(text), legacy)
        if (legacy) migration[key] = snapshot(host, state)
      } else if (key === 'realm') {
        const bytes = Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
        if (!host.check_realm(world.id, host.package_lock(), bytes)) throw new Error()
      } else {
        const region = regionData(host, save, text)
        if (!host.restore_region(key, region)) throw new Error()
        if (legacy) migration[key] = region
      }
    }
    if (!host.restore_items(initial) || !host.restore_player(spawn)) throw new Error()
    const state = playerData ? validatePlayer(host, JSON.parse(playerData), legacy) : undefined
    return { state, migration }
  } catch {
    throw new Error('cv:worldRead')
  }
}

export function regionData(host: Play, save: Revision, text: string) {
  if (save.lock !== undefined) return text
  const upgraded = host.upgrade_region(text)
  if (!upgraded) throw new Error('cv:worldRead')
  return upgraded
}

// Frozen v12 positions are independent of the current creative list.
const oldSlots = [
  'grass',
  'rock',
  'soil',
  'sand',
  'snow',
  'cedar',
  'leaves',
  'brick',
  'lamp',
  'slate',
].map((id) => 'craftverse:item:' + id)

// Only the frozen, unlocked v12 profile used untyped inventory IDs. Convert
// every stack, including kiln and dropped items, before the host validates it.
function upgradeV12Items(items: Partial<PersonalItems>): Partial<PersonalItems> {
  return JSON.parse(
    JSON.stringify(items, (key, value) => {
      if (key !== 'item') return value
      if (typeof value !== 'string' || !/^craftverse:[a-z][a-z0-9_]{0,63}$/.test(value))
        throw new Error('cv:worldRead')
      return value.replace(':', ':item:')
    }),
  )
}
export function snapshot(host: Play, camera: Camera) {
  const directory: string[] = JSON.parse(host.directory())
  const slots = camera.slots.map((i) => {
    if (i === -1) return null
    if (!directory[i]) throw new Error('cv:worldWrite')
    return directory[i]
  })
  return JSON.stringify({ ...camera, slots, body: host.player() })
}
export function validatePlayer(
  host: Play,
  state: Omit<Camera, 'slots'> & { body: string; slots: unknown[] },
  legacy: boolean,
): Camera {
  if (legacy && state.backpack !== undefined) {
    const { backpack, workshop } = state
    state = { ...state, ...upgradeV12Items({ backpack, workshop }) }
  }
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
    !Number.isInteger(selected) ||
    selected < 0 ||
    selected >= 9 ||
    !host.restore_player(body)
  )
    throw new Error()
  const directory: string[] = JSON.parse(host.directory())
  const indices = slots.map((v) => {
    if (!legacy && v === null) return -1
    const id = legacy ? (typeof v === 'number' && Number.isInteger(v) ? oldSlots[v] : undefined) : v
    const i = typeof id === 'string' ? directory.indexOf(id) : -1
    if (i < 0) throw new Error('cv:worldRead')
    return i
  })
  return { ...state, slots: indices }
}
