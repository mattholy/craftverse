import { mkdirSync, openSync, closeSync } from 'node:fs'
import { execFileSync } from 'node:child_process'

export function kind(version) {
  const match = /^v([1-9]\d{3})\.(\d{2})\.(\d{2})(?:-dev\.(\d{3}))?$/.exec(version)
  if (!match || match[4] === '000') return
  const date = match.slice(1, 4).join('-')
  const value = new Date(date)
  if (!Number.isFinite(value.valueOf()) || !value.toISOString().startsWith(date + 'T')) return
  return match[4] ? 'dev' : 'release'
}
export function day(time) {
  return (
    'v' +
    new Date(new Date(time).getTime() + 8 * 3600000).toISOString().slice(0, 10).replaceAll('-', '.')
  )
}
export function serial(date, n) {
  if (n < 1 || n > 999) throw new Error('Daily development sequence exhausted')
  return date + '-dev.' + String(n).padStart(3, '0')
}
export function local(root, now = new Date()) {
  mkdirSync(root, { recursive: true })
  const date = day(now)
  for (let i = 1; ; i++) {
    const v = serial(date, i)
    try {
      closeSync(openSync(root + '/' + v, 'wx'))
      return v
    } catch (error) {
      if (error.code !== 'EEXIST') throw error
    }
  }
}

// GitHub allocates immutable run numbers atomically. Require a contiguous
// history back to the day boundary, even if pages shift during pagination.
export async function ciVersion(run, list) {
  const date = day(run.created_at)
  let cursor = run.run_number - 1
  const seen = new Map()
  for (let page = 1; cursor > 0; page++) {
    const rows = await list(page)
    if (!rows.length) throw new Error('Missing CI run history')
    for (const row of rows) seen.set(row.run_number, day(row.created_at))
    while (cursor > 0 && seen.has(cursor)) {
      if (seen.get(cursor) !== date) return serial(date, run.run_number - cursor)
      cursor--
      if (run.run_number - cursor > 999) throw new Error('Daily development sequence exhausted')
    }
  }
  return serial(date, run.run_number)
}

export function identity() {
  const git = (...args) => execFileSync('git', args, { encoding: 'utf8' }).trim()
  const sha = process.env.GITHUB_SHA ?? git('rev-parse', 'HEAD')
  const version = process.env.CV_VERSION ?? local('.cv-builds')
  if (!kind(version) || !/^([a-f0-9]{40})$/.test(sha)) throw new Error('Invalid build identity')
  return {
    sha,
    version,
    source: process.env.GITHUB_RUN_ID ? 'ci' : 'local',
    run: process.env.GITHUB_RUN_ID,
    dirty: !process.env.GITHUB_RUN_ID && !!git('status', '--porcelain'),
  }
}
