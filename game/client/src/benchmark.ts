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
