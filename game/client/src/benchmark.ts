export function percentiles(values: number[]) {
  const sorted = [...values].sort((a, b) => a - b)
  const rank = (p: number) => sorted[Math.ceil(sorted.length * p) - 1] ?? null
  return { p50: rank(0.5), p95: rank(0.95), p99: rank(0.99) }
}

export interface Sample {
  interval: number
  mesh: number | null
  uploaded: number
  cpu: number
  faces: number
  wasm: number
  gpuBuffers: number
  scale: number
}
export const phases = ['still', 'flight', 'edit'] as const
export function summarize(phase: (typeof phases)[number], samples: Sample[]) {
  return {
    phase,
    frames: percentiles(samples.map((s) => s.interval)),
    long: samples.filter((s) => s.interval > 33.33).length,
    cpu: percentiles(samples.map((s) => s.cpu)),
    mesh: percentiles(samples.flatMap((s) => (s.mesh === null ? [] : [s.mesh]))),
    uploaded: samples.reduce((sum, s) => sum + s.uploaded, 0),
    peakWasm: Math.max(...samples.map((s) => s.wasm)),
    peakBuffers: Math.max(...samples.map((s) => s.gpuBuffers)),
    samples,
  }
}

// Use a slow recovery and a faster overload response. A failed promotion sets
// a ceiling for this scene so a stable load cannot toggle between two sizes.
export class Resolution {
  private step = 2
  private ceiling = 2
  private stable = 0
  private slow = 0
  get scale() {
    return 0.5 + this.step * 0.25
  }
  observe(ms: number) {
    this.slow = ms > 21 ? this.slow + 1 : Math.max(0, this.slow - 1)
    this.stable = ms < 17.5 ? this.stable + 1 : 0
    if (this.slow >= 6 && this.step > 0) {
      this.ceiling = --this.step
      this.stable = this.slow = 0
    } else if (this.stable >= 45 && this.step < this.ceiling) {
      this.step++
      this.stable = 0
    }
  }
  changeLoad() {
    this.ceiling = 2
    this.stable = this.slow = 0
  }
}
