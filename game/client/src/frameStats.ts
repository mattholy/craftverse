import { percentiles } from './benchmark'

// RAF counts display opportunities. Only a completed renderer call counts as a real frame.
export class FrameStats {
  private since = 0
  private last = 0
  private callbacks = 0
  private submissions = 0
  private intervals: number[] = []
  reset(now: number) {
    this.since = now
    this.callbacks = this.submissions = this.last = 0
    this.intervals = []
  }
  display() {
    this.callbacks++
  }
  submit(now: number) {
    this.submissions++
    if (this.last) this.intervals.push(now - this.last)
    this.last = now
    const elapsed = now - this.since
    if (elapsed < 1000) return
    const { p95, p99 } = percentiles(this.intervals)
    const stats = {
      render: Math.round((this.submissions * 1000) / elapsed),
      display: Math.round((this.callbacks * 1000) / elapsed),
      p95,
      p99,
    }
    this.since = now
    this.callbacks = this.submissions = 0
    this.intervals = []
    return stats
  }
}
