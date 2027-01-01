import { shallowRef } from 'vue'
export type Point = [number, number, number]
export type Pose = {
  tick: number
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
  pose = shallowRef<Pose>()
  drive?: (packet: string) => void
  yaw = 0
  pitch = -0.48
  seq = 0
  turn(e: PointerEvent) {
    this.yaw = (this.yaw + e.movementX * 0.005) % (Math.PI * 2)
    this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - e.movementY * 0.005))
  }
  motion(packet: string) {
    if (typeof packet !== 'string' || packet.length > 2048) return
    const p: Pose = JSON.parse(packet)
    if (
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
    this.pose.value = p
  }
  move(keys: Set<string>) {
    const p = this.pose.value
    if (!p) return
    const down = (key: string) => Number(keys.has(key))
    this.drive?.(
      JSON.stringify({
        tick: p.tick,
        seq: ++this.seq,
        yaw: this.yaw,
        pitch: this.pitch,
        right: down('KeyD') - down('KeyA'),
        forward: down('KeyW') - down('KeyS'),
        jump: keys.has('Space'),
      }),
    )
  }
}
