type Cue = 'step' | 'place' | 'wind'
export function sounds(layers: { owner: string; raw?: string }[]) {
  const cues = { step: 520, place: 920, wind: 310 }
  for (const { owner, raw } of layers) {
    if (!raw || raw.length > 4096) continue
    try {
      const doc = JSON.parse(raw)
      if (doc.format !== 1) continue
      for (const event of Object.keys(cues) as Cue[]) {
        const id = doc.events?.[event]
        if (
          typeof id !== 'string' ||
          !id.startsWith(owner + ':') ||
          !/^[a-z][a-z0-9_]{0,47}$/.test(id.slice(owner.length + 1))
        )
          continue
        const hz = doc.sounds?.[id]
        if (Number.isInteger(hz) && hz >= 80 && hz <= 8000) cues[event] = hz
      }
    } catch {
      /* A missing sound leaves the lower layer active. */
    }
  }
  return cues
}

// One graph per live world. Never retain a source across pause, failure or teardown.
export class Soundscape {
  private context?: AudioContext
  private noise?: AudioBuffer
  private last?: Float32Array
  private distance = 0
  private wind?: StereoPannerNode
  constructor(
    private cues: ReturnType<typeof sounds>,
    private volume: number,
    private caption?: (cue: Cue) => void,
  ) {}
  start() {
    if (!this.volume || this.context || !globalThis.AudioContext) {
      this.caption?.('wind')
      return
    }
    try {
      const ctx = (this.context = new AudioContext())
      const noise = (this.noise = ctx.createBuffer(1, ctx.sampleRate * 3, ctx.sampleRate))
      const samples = noise.getChannelData(0)
      for (let i = 0; i < samples.length; i++) samples[i] = Math.random() * 2 - 1
      this.wind = this.play('wind')
    } catch {
      this.stop()
    }
  }
  unlock() {
    if (this.context?.state === 'suspended') void this.context.resume().catch(() => {})
  }
  stop() {
    void this.context?.close().catch(() => {})
    this.context = this.noise = this.last = this.wind = undefined
    this.distance = 0
  }
  private play(cue: Cue, pan = 0, distance = 1) {
    this.caption?.(cue)
    const ctx = this.context
    if (!ctx || !this.noise) return
    const source = ctx.createBufferSource(),
      filter = ctx.createBiquadFilter(),
      gain = ctx.createGain(),
      stereo = ctx.createStereoPanner()
    source.buffer = this.noise
    source.loop = cue === 'wind'
    filter.frequency.value = this.cues[cue]
    stereo.pan.value = Math.min(1, Math.max(-1, pan))
    const now = ctx.currentTime
    const level =
      ((cue === 'wind' ? 0.075 : cue === 'step' ? 0.31 : 0.6) * this.volume) /
      100 /
      Math.max(1, distance * 0.55)
    gain.gain.setValueAtTime(0, now)
    gain.gain.linearRampToValueAtTime(level, now + (source.loop ? 0.6 : 0.005))
    source.connect(filter).connect(gain).connect(stereo).connect(ctx.destination)
    source.start()
    if (!source.loop) {
      const end = now + (cue === 'step' ? 0.115 : 0.21)
      gain.gain.exponentialRampToValueAtTime(0.0001, end)
      source.stop(end)
    }
    return stereo
  }
  move(eye: Float32Array, yaw: number, grounded: boolean) {
    const prev = this.last
    this.last = eye
    if (this.wind) this.wind.pan.value = Math.sin(yaw) * 0.45
    if (!prev || !grounded) {
      this.distance = 0
      return
    }
    const d = Math.hypot(eye[0]! - prev[0]!, eye[2]! - prev[2]!)
    if (d > 2) return
    this.distance += d
    if (this.distance >= 1.65) {
      this.distance -= 1.65
      this.play('step', 0, 1.65)
    }
  }
  place(hit: Float32Array, eye: Float32Array, yaw: number) {
    if (hit.length !== 6) return
    const [x, y, z] = [0, 1, 2].map((i) => hit[i]! + hit[i + 3]! + 0.5 - eye[i]!) as [
      number,
      number,
      number,
    ]
    const distance = Math.hypot(x, y, z)
    this.play('place', (z * Math.cos(yaw) - x * Math.sin(yaw)) / Math.max(1, distance), distance)
  }
}
