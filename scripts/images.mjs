import { execFileSync } from 'node:child_process'
import { cpSync, mkdtempSync, writeFileSync, mkdirSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import assert from 'node:assert/strict'
import { chromium } from '@playwright/test'
import { snapshot } from './pages.mjs'
const { CV_VERSION: version, GITHUB_SHA: sha } = process.env
const cpu = process.arch === 'arm64' ? 'aarch64' : 'x86_64'
const temp = mkdtempSync(join(tmpdir(), 'cv-images-'))
const docker = (...args) => execFileSync('docker', args, { encoding: 'utf8' }).trim()
const images = []
mkdirSync('dist/samples', { recursive: true })
for (const role of ['server', 'client']) {
  const context = join(temp, role)
  mkdirSync(context)
  const tag = 'craftverse-s1-' + role + ':' + version.toLowerCase() + '-' + sha.slice(0, 12)
  if (role === 'server') {
    execFileSync('tar', [
      '-xzf',
      'dist/samples/craftverse-server-' + version + '-linux-' + cpu + '.tar.gz',
      '-C',
      context,
      './craftverse-server',
    ])
  } else {
    const dir = 'dist/pages/' + version
    const { manifest } = snapshot(dir, version, sha)
    cpSync(dir, context + '/site', { recursive: true })
    writeFileSync(context + '/site/version.json', JSON.stringify(manifest))
    cpSync('scripts/images/static.mjs', context + '/static.mjs')
  }
  docker(
    'build',
    '--network=none',
    '-q',
    '-f',
    'scripts/images/' + role + '.Dockerfile',
    '--label',
    'org.opencontainers.image.version=' + version,
    '--label',
    'org.opencontainers.image.revision=' + sha,
    '-t',
    tag,
    context,
  )
  const info = JSON.parse(docker('image', 'inspect', tag))[0]
  const id = info.Id
  if (role === 'server') {
    const data = join(temp, 'data')
    mkdirSync(data)
    for (const status of ['created', 'restored']) {
      const out = docker('run', '--network=none', '--rm', '-v', data + ':/data', id)
      assert.ok(out.includes(version + ' ' + sha) && out.endsWith(status), out)
    }
  } else {
    const container = docker('run', '--rm', '-d', '-p', '127.0.0.1::8080', id)
    try {
      const url = 'http://' + docker('port', container, '8080/tcp')
      for (let n = 0; n < 40; n++) {
        if (
          await fetch(url)
            .then((r) => r.ok)
            .catch(() => false)
        )
          break
        await delay(100)
      }
      const browser = await chromium.launch()
      try {
        const page = await browser.newPage()
        await page.goto(url + '/#/diagnostics')
        await page.locator('footer[data-state=ready]').waitFor({ timeout: 8000 })
        assert.equal(await page.getByTestId('probe').innerText(), version + ' · Worker #1')
        assert.equal(await page.locator('footer').getAttribute('title'), sha)
      } finally {
        await browser.close()
      }
    } finally {
      docker('stop', '-t', '1', container)
    }
  }
  const file = role + '.tar'
  docker('save', '-o', 'dist/samples/' + file, tag)
  const index = JSON.parse(
    execFileSync('tar', ['-xOf', 'dist/samples/' + file, 'index.json'], { encoding: 'utf8' }),
  )
  const digest = index.manifests[0].digest
  images.push({
    role,
    version,
    sha,
    file,
    tag,
    platform: info.Os + '/' + info.Architecture,
    id,
    digest,
  })
  console.log(role, 'verified', id, digest)
}
writeFileSync('dist/samples/images.json', JSON.stringify(images, null, 2))
