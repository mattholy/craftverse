import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { readFileSync, writeFileSync, statSync, createReadStream } from 'node:fs'
import { createHash } from 'node:crypto'
import { prepare, verify, publish, roles } from './release.mjs'
import { digest } from './pages.mjs'

const root = 'dist/samples/'
const write = (file, value) => writeFileSync(root + file, JSON.stringify(value, null, 2) + '\n')
async function checksum(path) {
  const hash = createHash('sha256')
  for await (const chunk of createReadStream(path)) hash.update(chunk)
  return hash.digest('hex')
}
export async function rehearse(site, update) {
  const { version, sha } = site
  const request = {
    trigger: 'manual',
    version,
    sha,
    checkedSha: sha,
    checks: 'success',
    dirty: false,
  }
  const history = new Map()
  for (const patch of [
    { trigger: 'push' },
    { version: version + '-dev.001' },
    { version: 'v2026.02.29' },
    { checks: 'failure' },
    { dirty: true },
    { checkedSha: '0'.repeat(40) },
  ]) {
    assert.throws(() => prepare({ ...request, ...patch }, history), /Invalid/)
  }
  const draft = prepare(request, history)
  const other = '1'.repeat(40)
  assert.throws(() => prepare({ ...request, sha: other, checkedSha: other }, history), /Locked/)
  const arch = process.arch === 'arm64' ? 'aarch64' : 'x86_64'
  const entries = JSON.parse(readFileSync(root + 'images.json'))
  const observed = new Map()
  for (const role of roles.slice(2)) {
    const cpu = role === 'macos' ? 'aarch64' : role === 'windows' ? 'x86_64' : arch
    const file =
      role === 'sdk'
        ? 'mod_sdk-' + version + '.zip'
        : 'craftverse-server-' +
          version +
          '-' +
          role +
          '-' +
          cpu +
          (role === 'windows' ? '.zip' : '.tar.gz')
    const meta = JSON.parse(
      execFileSync('python3', [
        '-c',
        `import sys,tarfile,zipfile
p=sys.argv[1]
print((zipfile.ZipFile(p).read("build.json") if p.endswith(".zip") else tarfile.open(p).extractfile("./build.json").read()).decode())`,
        root + file,
      ]),
    )
    assert.ok(meta.sample && meta.version === version && meta.sha === sha)
    assert.equal(
      meta.target,
      {
        sdk: 'sdk',
        macos: 'aarch64-apple-darwin',
        linux: arch + '-unknown-linux-musl',
        windows: process.env.GITHUB_ACTIONS ? 'x86_64-pc-windows-msvc' : 'x86_64-pc-windows-gnu',
      }[role],
    )
    entries.push({ file, role, ...meta })
  }
  for (const entry of entries) {
    const path = root + entry.file
    const actual = { role: entry.role, size: statSync(path).size, checksum: await checksum(path) }
    if (entry.digest) {
      const index = JSON.parse(execFileSync('tar', ['-xOf', path, 'index.json']))
      actual.digest = index.manifests[0].digest
      assert.equal(actual.digest, entry.digest)
    }
    observed.set(entry.file, actual)
    Object.assign(entry, actual)
  }
  const manifest = {
    sample: true,
    version,
    sha,
    items: entries,
    site,
    compatibility: { engineABI: 1, sdk: 'draft-1', world: 'probe only' },
  }
  const read = (file) => observed.get(file)
  assert.throws(() => verify(draft, manifest, read, 'production'))
  const failures = []
  for (const role of roles) {
    for (const fault of [
      'missing',
      'version',
      'download',
      'checksum',
      ...(['client', 'server'].includes(role) ? ['digest'] : []),
    ]) {
      const invalid = structuredClone(manifest)
      const item = invalid.items.find((x) => x.role === role)
      if (fault === 'missing') invalid.items.splice(invalid.items.indexOf(item), 1)
      if (fault === 'version') item.version = 'v2025.01.01'
      if (fault === 'download') item.file = 'unavailable'
      if (fault === 'checksum') item.checksum = '0'.repeat(64)
      if (fault === 'digest') item.digest = 'sha256:' + '0'.repeat(64)
      assert.throws(() => verify(draft, invalid, read, 'rehearsal'))
      failures.push({ role, fault })
    }
  }
  const uploaded = []
  assert.throws(
    () =>
      publish(
        draft,
        manifest,
        read,
        (item) => {
          if (item.role === 'sdk') return null
          uploaded.push(item.role)
          return item.checksum
        },
        'rehearsal',
      ),
    /Upload failed/,
  )
  assert.deepEqual(uploaded, ['server', 'client'])
  assert.equal(draft.status, 'draft')
  const event = publish(
    prepare(request, history),
    manifest,
    read,
    (item) => {
      uploaded.push(item.role)
      return item.checksum
    },
    'rehearsal',
  )
  assert.deepEqual(uploaded, roles)
  assert.throws(() => prepare(request, history), /Locked/)
  write('manifest.json', manifest)
  assert.equal(event.hash, digest(readFileSync(root + 'manifest.json')))
  const results = await update(event)
  writeFileSync(
    root + 'SHA256SUMS',
    entries.map((e) => e.checksum + '  ' + e.file).join('\n') + '\n',
  )
  write('report.json', {
    event,
    failures,
    uploaded,
    results,
    toy: 'deferred',
    ci: process.env.GITHUB_RUN_ID ?? null,
  })
  console.log('Release rehearsal passed', event.id, failures.length, 'faults rejected')
}
