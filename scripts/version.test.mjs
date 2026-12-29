import { test } from 'node:test'
import assert from 'node:assert/strict'
import { mkdtempSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { kind, local, ciVersion, serial } from './version.mjs'
test('calendar and local counter', () => {
  assert.equal(kind('v2024.02.29'), 'release')
  for (const v of [
    'v2025.02.29',
    'v2026.1.01',
    'v2026.00.01',
    'v2026.04.31',
    'v2026.01.01-dev.000',
    'v2026.01.01-dev.10',
  ])
    assert.equal(kind(v), undefined)
  const root = mkdtempSync(join(tmpdir(), 'cv-count-'))
  const now = '2026-12-29T15:59:59Z'
  assert.equal(local(root, now), 'v2026.12.29-dev.001')
  assert.equal(local(root, now), 'v2026.12.29-dev.002')
  assert.equal(local(root, '2026-12-29T16:00:00Z'), 'v2026.12.30-dev.001')
  assert.throws(() => serial('v2026.12.29', 1000), /exhausted/)
})
test('parallel workflow runs, page overlap, retries after midnight and missing history', async () => {
  const rows = Array.from({ length: 201 }, (_, i) => ({
    run_number: i + 1,
    created_at: i === 0 ? '2026-12-29T15:59:59Z' : '2026-12-29T16:00:00Z',
  }))
  const list = async (page) => rows.toReversed().slice((page - 1) * 90, (page - 1) * 90 + 100)
  const versions = await Promise.all(rows.slice(1).map((run) => ciVersion(run, list)))
  assert.equal(new Set(versions).size, 200)
  assert.equal(await ciVersion(rows[200], list), 'v2026.12.30-dev.200')
  await assert.rejects(
    ciVersion(rows[200], async () => []),
    /Missing/,
  )
})
