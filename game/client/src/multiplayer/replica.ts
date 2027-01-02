import { defaults, held } from '../settings'
import { Chat } from './chat'
import { shallowRef } from 'vue'
import { contentName } from '../contentId'
import type { TableOperation } from '../BlockPanel.vue'
import type { Stack } from '../ui/host'
import { palette, slots, validPanel, type GuestPanel } from './panels'
export type Point = [number, number, number]
type Part = [number, number, number, number, number, number]

function validObjects(value: unknown): value is [Point, number][] {
  return (
    Array.isArray(value) &&
    value.length <= 256 &&
    value.every(
      (d) =>
        Array.isArray(d) &&
        d.length === 2 &&
        Array.isArray(d[0]) &&
        d[0].length === 3 &&
        d[0].every(Number.isFinite) &&
        Number.isInteger(d[1]) &&
        d[1] >= 0 &&
        d[1] <= 0xffffff,
    )
  )
}

function validPart(v: unknown): v is Part {
  return (
    Array.isArray(v) &&
    v.length === 6 &&
    v.every((n) => Number.isInteger(n) && n >= 0 && n <= 16) &&
    v[0] < v[3] &&
    v[1] < v[4] &&
    v[2] < v[5]
  )
}

export type Pose = {
  tick: number
  last: number
  ack: number
  scope: string
  eye: Point
  yaw: number
  pitch: number
  target: number[]
  liquidUse?: { slots: number[]; target: number[] }
  peers: number[][]
  build: boolean
  mining?: number
}
// Session-local only. Positions supplied by peers are never used as movement requests.
export class Replica {
  chat = new Chat()
  constructor() {
    this.chat.send = (text) => this.send?.(JSON.stringify({ say: text }))
  }
  models = shallowRef(new Map<string, Part[]>())
  tiles = shallowRef(new Map<string, number[]>())
  checksum = shallowRef<number>()
  revision = 0
  send?: (packet: string) => void
  receipt = shallowRef('')
  name?: (id: string) => string
  bag = shallowRef<(Stack | null)[]>([])
  travel = shallowRef<string[]>([])
  block = ''
  creative = shallowRef(false)
  palette = shallowRef<string[]>([])
  placed = shallowRef('')
  selected = shallowRef(0)
  panel = shallowRef<GuestPanel>()
  private panelSince = 0
  private lastPatchOrder = -1
  private waitForPanel = false
  private closeQueued = false
  pending = shallowRef(false)
  private submitted = 0
  readonly digging = shallowRef<{ target: number[]; slot: number }>()
  private lastDigTick = -1
  startDig() {
    const p = this.pose.value
    if (
      !p?.build ||
      this.creative.value ||
      this.checksum.value === undefined ||
      this.pending.value ||
      this.panel.value ||
      this.digging.value ||
      p.target.length !== 6
    )
      return
    this.digging.value = { target: p.target, slot: this.selected.value }
  }
  stopDig() {
    this.digging.value = undefined
  }
  result(code: string, last?: number) {
    if (!this.pending.value) return
    if (code !== 'working' && code !== 'busy') this.stopDig()
    this.receipt.value = code
    // Busy or malformed orders leave the serial reusable.
    this.settle(last === undefined ? code === 'ok' : last === this.submitted)
  }
  private settle(consumed = true) {
    // Control, motion and patches travel on independent channels. Avoid a
    // second click against the old revision even if the receipt arrived first.
    if (!this.pending.value || !this.receipt.value) return
    if (
      consumed &&
      ((this.pose.value?.last ?? 0) < this.submitted ||
        (this.waitForPanel && this.lastPatchOrder < this.submitted))
    )
      return
    this.pending.value = false
    if (this.closeQueued) {
      this.closeQueued = false
      this.closePanel()
    }
  }
  order(action: unknown, waitForPanel = false) {
    const p = this.pose.value
    if (
      !p ||
      p.build === false ||
      !Number.isSafeInteger(p.last) ||
      this.pending.value ||
      !this.send ||
      (this.panel.value && !waitForPanel)
    )
      return
    this.waitForPanel = waitForPanel
    this.pending.value = true
    this.receipt.value = ''
    this.submitted = p.last + 1
    this.send(JSON.stringify({ n: this.submitted, scope: p.scope, tick: p.tick, action }))
  }
  get useTarget() {
    const p = this.pose.value
    return p?.liquidUse?.slots.includes(this.selected.value) ? p.liquidUse.target : p?.target
  }
  openPanel() {
    const p = this.pose.value
    const target = this.useTarget
    if (!p?.build || this.panel.value || this.checksum.value === undefined || target?.length !== 6)
      return
    const slot = this.selected.value
    if (!Number.isInteger(slot) || slot < 0 || slot >= 9) return
    this.order({ panel: { open: { slot, target } } }, true)
  }
  operate(action: TableOperation | { recipe: string }) {
    const revision = this.panel.value?.revision
    if (!this.pose.value?.build || revision == null || this.checksum.value === undefined) return
    this.order({ panel: { table: { revision, action } } }, true)
  }
  closePanel() {
    if (!this.panel.value) return
    if (this.pending.value) this.closeQueued = true
    else this.order({ panel: 'close' }, true)
  }
  edit(place: boolean) {
    this.order({
      edit: {
        target: this.pose.value?.target,
        place,
        item: this.creative.value
          ? place
            ? this.placed.value || this.block
            : ''
          : String(this.selected.value),
      },
    })
  }
  far = shallowRef<number[][]>([])
  mobs = shallowRef<[Point, number, number][]>([])
  drops = shallowRef<[Point, number][]>([])
  falling = shallowRef<[Point, number][]>([])
  devices = shallowRef<[Point, number, number | null][]>([])
  weather = shallowRef<{ rain: boolean; night: boolean }>()
  kiln = shallowRef(0)
  private scope = ''
  private since = -1
  private lastPatchTick = -1
  bulk(data: string) {
    const packet = JSON.parse(data)
    const { scope, base, revision, tick, edits, panel, last } = packet
    // "block" is the host's selected placeable inventory item, not a state.
    const {
      bag,
      travel,
      block,
      creative,
      mobs,
      devices,
      weather,
      kiln,
      far,
      drops = [],
      falling = [],
    } = packet
    if (
      !this.scope ||
      scope !== this.scope ||
      !Number.isSafeInteger(tick) ||
      !Number.isSafeInteger(revision) ||
      !Number.isSafeInteger(base) ||
      tick < this.since ||
      tick < this.lastPatchTick ||
      revision <= this.revision ||
      (base && base !== this.revision) ||
      (last !== undefined &&
        (!Number.isSafeInteger(last) || last < 0 || last < this.lastPatchOrder)) ||
      (creative !== undefined && typeof creative !== 'boolean') ||
      (panel != null && (last === undefined || !validPanel(panel, creative))) ||
      (packet.palette != null && (base !== 0 || !creative || !palette(packet.palette))) ||
      !validObjects(drops) ||
      !validObjects(falling) ||
      (block != null && !contentName(block, 'item')) ||
      (travel !== undefined &&
        (!Array.isArray(travel) || !travel.every((id) => contentName(id, 'world')))) ||
      (bag !== undefined && !slots(bag)) ||
      !Array.isArray(edits) ||
      edits.length > 10000
    )
      return
    const tiles = new Map<string, number[]>(base ? this.tiles.value : [])
    for (const tile of edits) {
      if (!Array.isArray(tile) || tile.length !== 4 || !tile.every(Number.isSafeInteger)) return
      const k = tile.slice(0, 3).join(',')
      if (tile[3] < 0) tiles.delete(k)
      else tiles.set(k, tile)
    }
    if (tiles.size > 5000) return
    const models = new Map<string, Part[]>()
    if (packet.models !== undefined) {
      if (!Array.isArray(packet.models) || packet.models.length > 128) return
      for (const row of packet.models) {
        if (!Array.isArray(row) || row.length !== 2) return
        const [at, parts] = row
        if (
          !Array.isArray(at) ||
          at.length !== 3 ||
          !at.every(Number.isSafeInteger) ||
          !Array.isArray(parts) ||
          !parts.length ||
          parts.length > 9 ||
          !parts.every(validPart)
        )
          return
        const key = at.join(',')
        if (!tiles.has(key) || models.has(key)) return
        models.set(key, parts)
      }
    }
    const expected = packet.sum
    if (expected !== undefined) {
      const calculated = [...tiles.values()]
        .sort((a, b) => a[0]! - b[0]! || a[1]! - b[1]! || a[2]! - b[2]!)
        .reduce((sum, t) => t.reduce((n, x) => (Math.imul(n, 31) + x) >>> 0, sum), 0)
      if (calculated !== expected) {
        this.checksum.value = undefined
        return
      }
      this.checksum.value = expected
    }
    // A missed delta can contain a skyline invalidation. Never retain that
    // snapshot across a discontinuous baseline or let it displace near tiles.
    if (base === 0 && revision !== this.revision + 1) this.far.value = []
    if (far != null) {
      const valid =
        Array.isArray(far) &&
        far.length <= 289 &&
        far.every(
          (t) =>
            Array.isArray(t) &&
            t.length === 4 &&
            t.every(Number.isSafeInteger) &&
            t[3] >= 0 &&
            t[3] <= 0xffffff,
        )
      this.far.value = valid ? far : []
    }
    this.lastPatchTick = tick
    this.mobs.value = mobs ?? []
    this.drops.value = drops
    this.falling.value = falling
    this.devices.value = devices ?? []
    this.weather.value = weather
    this.kiln.value = kiln
    this.bag.value = bag ?? []
    this.travel.value = travel ?? []
    this.block = block ?? ''
    this.creative.value = !!creative
    if (this.pose.value?.build && tick >= this.panelSince) {
      // Oversize snapshots may omit the book but the grid is still writable.
      if (panel?.kind === 'crafting' && panel.revision != null) panel.recipes ??= []
      this.panel.value = panel ?? undefined
      if (!base || !creative) {
        this.palette.value = packet.palette ?? []
        if (!this.palette.value.includes(this.placed.value)) this.placed.value = this.block
      }
    }
    if (last !== undefined) this.lastPatchOrder = last
    this.revision = revision
    this.models.value = models
    this.tiles.value = tiles
    this.settle()
  }
  pose = shallowRef<Pose>()
  drive?: (packet: string) => void
  yaw = 0
  pitch = -0.48
  seq = 0
  readonly metrics = shallowRef({ ping: 0, jitter: 0, loss: 0, tps: 0 })
  private sent = new Map<number, number>()
  private samples: { tick: number; time: number }[] = []
  private sample(p: Pose, now: number) {
    const first = this.samples[0]
    if (first && now - first.time > 10000) this.samples = []
    this.samples.push({ tick: p.tick, time: now })
    if (this.samples.length > 60) this.samples.shift()
    const initial = this.samples[0]!
    const ticks = p.tick - initial.tick
    const elapsed = now - initial.time
    const sent = this.sent.get(p.ack)
    const previous = this.metrics.value
    const ping = sent === undefined ? previous.ping : Math.round(now - sent)
    if (sent !== undefined) this.sent.delete(p.ack)
    this.metrics.value = {
      ping,
      jitter: previous.ping
        ? Math.round(previous.jitter * 0.8 + Math.abs(ping - previous.ping) * 0.2)
        : 0,
      loss: ticks ? Math.round(100 * (1 - (this.samples.length - 1) / ticks)) : 0,
      tps: elapsed >= 500 ? Math.round((ticks * 1000) / elapsed) : 0,
    }
  }
  turn(e: PointerEvent) {
    this.yaw = (this.yaw + e.movementX * 0.005) % (Math.PI * 2)
    this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - e.movementY * 0.005))
  }
  motion(packet: string, now = performance.now()) {
    if (typeof packet !== 'string' || packet.length > 2048) return
    const p: Pose = JSON.parse(packet)
    if (
      !contentName(p.scope, 'world') ||
      !Number.isSafeInteger(p.tick) ||
      p.tick <= (this.pose.value?.tick ?? -1) ||
      p.eye?.length !== 3 ||
      !p.eye.every(Number.isFinite) ||
      !Array.isArray(p.peers) ||
      !Array.isArray(p.target) ||
      (p.target.length !== 0 && (p.target.length !== 6 || !p.target.every(Number.isFinite))) ||
      (p.liquidUse !== undefined &&
        (!Array.isArray(p.liquidUse?.slots) ||
          p.liquidUse.slots.length > 9 ||
          !p.liquidUse.slots.every((i) => Number.isInteger(i) && i >= 0 && i < 9) ||
          !Array.isArray(p.liquidUse.target) ||
          p.liquidUse.target.length !== 6 ||
          !p.liquidUse.target.every(Number.isFinite))) ||
      (p.mining !== undefined && (!Number.isInteger(p.mining) || p.mining < 0 || p.mining > 100)) ||
      (p.build !== undefined && typeof p.build !== 'boolean') ||
      (p.last !== undefined &&
        (!Number.isSafeInteger(p.last) || p.last < (this.pose.value?.last ?? 0))) ||
      !Number.isFinite(p.yaw) ||
      !Number.isFinite(p.pitch)
    )
      return
    if (!this.pose.value) {
      this.yaw = p.yaw
      this.pitch = p.pitch
    }
    const held = this.digging.value
    if (held && held.target.some((v, i) => p.target[i] !== v)) this.stopDig()
    if (this.scope !== p.scope || p.build !== this.pose.value?.build) {
      this.stopDig()
      this.panelSince = this.pose.value ? p.tick : 0
      this.panel.value = undefined
      this.palette.value = []
      this.placed.value = ''
      this.closeQueued = false
      this.waitForPanel = false
    }
    if (this.scope !== p.scope) {
      this.scope = p.scope
      this.since = this.pose.value ? p.tick : 0
      this.revision = 0
      this.lastPatchTick = -1
      this.kiln.value = 0
      this.bag.value = []
      this.travel.value = []
      this.block = ''
      this.creative.value = false
      this.selected.value = 0
      this.checksum.value = undefined
      this.far.value = []
      this.mobs.value = []
      this.drops.value = []
      this.falling.value = []
      this.devices.value = []
      this.weather.value = undefined
      this.models.value = new Map()
      this.tiles.value = new Map()
    }
    this.sample(p, now)
    this.pose.value = p
    this.settle()
  }
  move(keys: Set<string>, now = performance.now(), settings = defaults) {
    const p = this.pose.value
    if (!p) return
    const down = (key: string) => Number(keys.has(key))
    // Stay inside the authority's acceptance window even during prolonged
    // one-way loss. Retransmit only the latest input until an ack arrives.
    this.seq = Math.min(this.seq + 1, (p.ack ?? 0) + 256)
    this.sent.set(this.seq, now)
    this.sent.delete(this.seq - 65)
    if (
      this.digging.value &&
      (this.panel.value ||
        this.creative.value ||
        this.checksum.value === undefined ||
        this.digging.value.slot !== this.selected.value)
    )
      this.stopDig()
    this.drive?.(
      JSON.stringify({
        tick: p.tick,
        seq: this.seq,
        mining: !this.creative.value && p.build ? !!this.digging.value : undefined,
        yaw: this.yaw,
        pitch: this.pitch,
        right: down(settings.right) - down(settings.left),
        forward: down(settings.forward) - down(settings.back),
        jump: keys.has(settings.jump),
        sprint: held(keys, settings.sprint),
        crouch: held(keys, settings.crouch),
        crawl: held(keys, settings.crawl),
      }),
    )
    // Heartbeats only keep progress live. A reliable, acknowledged edit
    // is still required to break a block and receive the drop exactly once.
    if (this.digging.value && !this.pending.value && this.lastDigTick !== p.tick) {
      this.lastDigTick = p.tick
      this.edit(false)
    }
  }
}
