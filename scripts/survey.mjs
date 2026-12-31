import { execFileSync } from 'node:child_process'
import { mkdirSync, writeFileSync } from 'node:fs'
import assert from 'node:assert/strict'

const mode = process.argv[2] ?? 'spawn'
assert(['wild', 'spawn'].includes(mode))
const wild = mode === 'wild'
const output = execFileSync(
  'cargo',
  [
    'run',
    '-q',
    '--release',
    '--locked',
    '-p',
    'craftverse-content',
    '--example',
    'survey',
    '--',
    mode,
  ],
  { encoding: 'utf8', maxBuffer: 16 * 1024 * 1024 },
)
const rows = output
  .trim()
  .split('\n')
  .map((s) => JSON.parse(s))
mkdirSync('dist/survey', { recursive: true })
writeFileSync('dist/survey/' + mode + '.jsonl', output)
assert.deepEqual(
  rows.map((r) => (wild ? r.seed * 10 + r.sample : r.seed)),
  Array.from({ length: wild ? 1000 : 100 }, (_, i) => i),
)
const failed = rows.filter((r) => !r.ok)
const ticks = rows.map((r) => r.first ?? Infinity).sort((a, b) => a - b)
const seconds = (p) => ticks[Math.ceil((ticks.length * p) / 100) - 1] / 60
const summary = {
  total: rows.length,
  passed: rows.length - failed.length,
  missing: ticks.filter((t) => !Number.isFinite(t)).length,
  p46Seconds: seconds(46),
  p86Seconds: seconds(86),
  medianSeconds: seconds(50),
  p90Seconds: seconds(90),
  withinTwoToFiveMinutes: ticks.filter((n) => n >= 7200 && n <= 18000).length,
  failed: failed.map(({ seed, sample, origin, site }) => ({
    seed,
    sample,
    origin,
    center: site?.center,
    connected: site?.connected,
  })),
}
console.log(JSON.stringify(summary))
if (wild) assert(summary.p86Seconds <= 480 && summary.p90Seconds <= 480)
else assert(summary.passed >= 90)
