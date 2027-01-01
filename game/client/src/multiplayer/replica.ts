import { defaults, held } from '../settings'
import { Chat } from './chat'
import { shallowRef } from 'vue'
import { contentName } from '../contentId'
export type Point = [number, number, number]
export type Pose = {
  tick: number
  last: number
  ack: number
  scope: string
  eye: Point
  yaw: number
  pitch: number
  target: number[]
  peers: number[][]
  build: boolean
}
// Session-local only. Positions supplied by peers are never used as movement requests.
export class Replica {
  chat = new Chat()
  constructor() {
    this.chat.send = (text) => this.send?.(JSON.stringify({ say: text }))
  }
  tiles = shallowRef(new Map<string, number[]>())
  checksum = shallowRef<number>()
  revision = 0
  send?: (packet: string) => void
  receipt = shallowRef('')
  bag = shallowRef<({ item: string; count: number } | null)[]>([])
  travel = shallowRef<string[]>([])
  block = ''
  creative = false
  pending = shallowRef(false)
  private submitted = 0
  result(code: string, last?: number) {
    this.receipt.value = code
    // The reliable receipt can arrive before the datagram carrying the new serial.
    const consumed = last === undefined ? code === 'ok' : last === this.submitted
    this.pending.value = consumed && (this.pose.value?.last ?? 0) < this.submitted
  }
  order(action: unknown) {
    const p = this.pose.value
    if (!p || this.pending.value || !this.send) return
    this.pending.value = true
    this.receipt.value = ''
    this.submitted = p.last + 1
    this.send(JSON.stringify({ n: this.submitted, scope: p.scope, tick: p.tick, action }))
  }
  edit(place: boolean) {
    this.order({
      edit: {
        target: this.pose.value?.target,
        place,
        item: this.creative ? (place ? this.block : '') : '0',
      },
    })
  }
  far = shallowRef<number[][]>([])
  mobs = shallowRef<[Point, number, number][]>([])
  drops = shallowRef<[Point, number][]>([])
  devices = shallowRef<[Point, number, number | null][]>([])
  weather = shallowRef<{ rain: boolean; night: boolean }>()
  kiln = shallowRef(0)
  private scope = ''
  private since = -1
  private lastPatchTick = -1
  bulk(data: string) {
    const packet = JSON.parse(data)
    const { scope, base, revision, tick, edits } = packet
    // "block" is the host's selected placeable inventory item, not a state.
    const { bag, travel, block, creative, mobs, devices, weather, kiln, far, drops = [] } = packet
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
      !Array.isArray(drops) ||
      drops.length > 256 ||
      !drops.every(
        (d) =>
          Array.isArray(d) &&
          d.length === 2 &&
          Array.isArray(d[0]) &&
          d[0].length === 3 &&
          d[0].every(Number.isFinite) &&
          Number.isInteger(d[1]) &&
          d[1] >= 0 &&
          d[1] <= 0xffffff,
      ) ||
      (block != null && !contentName(block, 'item')) ||
      (travel !== undefined &&
        (!Array.isArray(travel) || !travel.every((id) => contentName(id, 'world')))) ||
      (bag !== undefined &&
        (!Array.isArray(bag) ||
          !bag.every((slot) => slot === null || contentName(slot?.item, 'item')))) ||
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
    this.devices.value = devices ?? []
    this.weather.value = weather
    this.kiln.value = kiln
    this.bag.value = bag ?? []
    this.travel.value = travel ?? []
    this.block = block ?? ''
    this.creative = creative
    this.revision = revision
    this.tiles.value = tiles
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
      !Number.isFinite(p.yaw) ||
      !Number.isFinite(p.pitch)
    )
      return
    if (!this.pose.value) {
      this.yaw = p.yaw
      this.pitch = p.pitch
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
      this.creative = false
      this.checksum.value = undefined
      this.far.value = []
      this.mobs.value = []
      this.drops.value = []
      this.devices.value = []
      this.weather.value = undefined
      this.tiles.value = new Map()
    }
    this.sample(p, now)
    this.pose.value = p
    if (this.receipt.value && p.last >= this.submitted) this.pending.value = false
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
    this.drive?.(
      JSON.stringify({
        tick: p.tick,
        seq: this.seq,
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
  }
}
