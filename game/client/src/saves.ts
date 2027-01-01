import { rescue } from './transfer'
import { ref } from 'vue'
import { readRecord, type Batch, type Revision } from './storage'
import type { Play } from './generated/gpu.js'
import { snapshot, type Camera } from './checkpoint'

async function publish(batch: Batch) {
  const worker = new Worker(new URL('./save.worker.ts', import.meta.url), { type: 'module' })
  try {
    return await new Promise<Revision>((resolve, reject) => {
      worker.onmessage = ({ data }: MessageEvent<Revision | string>) =>
        typeof data === 'string' ? reject(new Error(data)) : resolve(data)
      worker.onerror = worker.onmessageerror = () => reject(new Error('cv:worldWrite'))
      worker.postMessage(batch)
    })
  } finally {
    worker.terminate()
  }
}

export class Saves {
  readonly status = ref<'dirty' | 'saving' | 'saved' | 'failed'>('dirty')
  readonly full = ref(false)
  rescue() {
    const { dir, world, base } = this.target
    return rescue(dir, world, base)
  }
  async guest(publicKey: string) {
    const { base, dir, world } = this.target
    const key = 'player/' + publicKey
    const hash = base.records[key]
    return hash ? readRecord(dir, world.id, key, hash) : ''
  }
  private pending = new Set<string>()
  private version = 0
  private running?: Promise<boolean>
  private lastPlayer?: string

  constructor(
    private host: Play,
    private player: string,
    private camera: () => Camera,
    private target: Omit<Batch, 'changes'> & { migration?: Record<string, string> },
    private write = publish,
  ) {
    if (target.base.records[player] && target.base.lock === target.lock) {
      this.lastPlayer = this.snapshot()
      this.status.value = 'saved'
    }
  }
  private snapshot() {
    return snapshot(this.host, this.camera())
  }
  mark() {
    this.version++
    if (this.status.value === 'saved') this.status.value = 'dirty'
  }
  save(): Promise<boolean> {
    if (this.running) return this.running
    if (this.status.value === 'saved') return Promise.resolve(true)
    this.running = this.flush().finally(() => {
      this.running = undefined
    })
    return this.running
  }
  private async flush() {
    const version = this.version
    this.status.value = 'saving'
    try {
      for (const key of this.host.take_regions()) this.pending.add(key)
      const current = this.snapshot()
      const changes: Record<string, string> = {
        ...this.target.migration,
        ...JSON.parse(this.host.party_records()),
      }
      if (current !== this.lastPlayer) changes[this.player] = current
      for (const key of this.pending) changes[key] = this.host.region(key)!
      if (Object.keys(changes).length)
        this.target.base = await this.write({ ...this.target, changes })
      this.target.migration = undefined
      this.lastPlayer = current
      this.pending.clear()
      this.status.value = this.version === version ? 'saved' : 'dirty'
      return true
    } catch (e) {
      this.full.value = e instanceof Error && e.message === 'cv:quota'
      this.status.value = 'failed'
      return false
    }
  }
}
