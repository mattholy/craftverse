import { generator, type Job } from './generate'

export function workerCount(cores: number, requested = cores - 1) {
  if (!Number.isFinite(cores) || !Number.isFinite(requested)) return 0
  return Math.max(0, Math.floor(Math.min(cores - 1, requested, 8)))
}

interface Slot {
  worker?: Worker
  stop?: () => void
}

/** The scheduler owns all waiting work. Each slot can hold just one request. */
export class TerrainPool {
  private slots: Slot[] = []
  private local?: ReturnType<typeof generator>
  private closed = false
  constructor(
    private module: WebAssembly.Module,
    requested?: number,
  ) {
    const count = workerCount(navigator.hardwareConcurrency ?? 1, requested)
    if (typeof Worker !== 'undefined') {
      for (let i = 0; i < count; i++) {
        let worker: Worker | undefined
        try {
          worker = new Worker(new URL('./terrain.worker.ts', import.meta.url), { type: 'module' })
          worker.postMessage(module)
          this.slots.push({ worker })
        } catch {
          worker?.terminate()
          break
        }
      }
    }
    if (!this.slots.length) this.slots.push({})
  }
  get capacity() {
    return this.slots.length
  }
  get workers() {
    return this.slots.filter((s) => s.worker).length
  }
  async run(job: Job): Promise<Int32Array> {
    const slot = this.slots.find((s) => !s.stop)
    if (this.closed || !slot) throw new Error(this.closed ? 'cv:closed' : 'cv:busy')
    return new Promise((resolve, reject) => {
      let timer: ReturnType<typeof setTimeout>
      const finish = (value: Int32Array | Error) => {
        clearTimeout(timer)
        if (slot.worker)
          slot.worker.onmessage = slot.worker.onerror = slot.worker.onmessageerror = null
        slot.stop = undefined
        if (value instanceof Int32Array) resolve(value)
        else reject(value)
      }
      slot.stop = () => finish(new DOMException('cv:closed', 'AbortError'))
      const fallback = () => {
        clearTimeout(timer)
        if (slot.worker) {
          slot.worker.onmessage = slot.worker.onerror = slot.worker.onmessageerror = null
          slot.worker.terminate()
        }
        slot.worker = undefined
        // Yield between sections even on hosts without workers.
        timer = setTimeout(() => {
          try {
            this.local ??= generator(this.module)
            finish(this.local(job))
          } catch (error) {
            finish(error instanceof Error ? error : new Error(String(error)))
          }
        }, 0)
      }
      if (!slot.worker) return fallback()
      slot.worker.onmessage = ({ data }) =>
        finish(data instanceof Int32Array ? data : new Error(String(data)))
      slot.worker.onerror = slot.worker.onmessageerror = fallback
      timer = setTimeout(fallback, 10000)
      try {
        slot.worker.postMessage(job)
      } catch {
        fallback()
      }
    })
  }
  close() {
    this.closed = true
    for (const slot of this.slots) {
      slot.stop?.()
      slot.worker?.terminate()
    }
    this.slots = []
    this.local = undefined
  }
}
