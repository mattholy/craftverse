import { execFileSync } from 'node:child_process'
import { cpSync, mkdtempSync, writeFileSync, mkdirSync, rmSync } from 'node:fs'
import { get } from 'node:http'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { setTimeout as delay } from 'node:timers/promises'
import assert from 'node:assert/strict'
import { chromium } from '@playwright/test'
import { snapshot, validateSite } from './pages.mjs'

const { CV_VERSION: version, GITHUB_SHA: sha } = process.env
const release = process.argv[2] === '--release'
const output = release ? 'dist/release' : 'dist/samples'
const docker = (...args) => execFileSync('docker', args, { encoding: 'utf8' }).trim()
const images = []
mkdirSync(output, { recursive: true })

async function checkContainer(id, port, check, ...args) {
  const container = docker('run', '--rm', '-d', '-p', '127.0.0.1::' + port, ...args, id)
  try {
    const url = 'http://' + docker('port', container, port + '/tcp')
    // The panel checks its configured Host even with an ephemeral test port.
    for (let n = 0; n < 100; n++) {
      const ready = await new Promise((resolve) => {
        get(url, { headers: { Host: '127.0.0.1:' + port } }, (response) => {
          response.resume()
          resolve(response.statusCode === 200)
        }).on('error', () => resolve(false))
      })
      if (ready) return await check(url)
      await delay(100)
    }
    throw new Error('Container did not become ready on ' + port)
  } finally {
    docker('stop', '-t', '5', container)
  }
}

async function checkServer(id) {
  const volume = docker('volume', 'create')
  const mount = volume + ':/data'
  try {
    for (const status of ['created', 'restored']) {
      const out = docker(
        'run',
        '--network=none',
        '--rm',
        '-v',
        mount,
        '--entrypoint',
        'craftverse-server',
        id,
        '--probe',
        '/data',
      )
      assert.ok(out.includes(version + ' ' + sha) && out.endsWith(status), out)
    }
    await checkContainer(id, 8081, () => {}, '-v', mount, '-e', 'CV_ORIGIN=http://localhost:8080')
  } finally {
    docker('volume', 'rm', volume)
  }
}

async function checkClient(url) {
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
}

const context = mkdtempSync(join(tmpdir(), 'cv-client-'))
try {
  const dir = 'dist/pages/' + version
  const site = snapshot(dir, version, sha)
  validateSite(site)
  cpSync(dir, context + '/site', { recursive: true })
  writeFileSync(context + '/site/version.json', JSON.stringify(site.manifest))
  cpSync('scripts/images/static.mjs', context + '/static.mjs')
  for (const role of ['server', 'client']) {
    const server = role === 'server'
    const tag =
      'craftverse-' +
      (release ? 'release' : 'sample') +
      '-' +
      role +
      ':' +
      version +
      '-' +
      sha.slice(0, 12)
    docker(
      'build',
      '--provenance=false',
      '-q',
      '-f',
      server ? 'server/Dockerfile' : 'scripts/images/client.Dockerfile',
      ...(server
        ? ['--build-arg', 'CV_VERSION=' + version, '--build-arg', 'GITHUB_SHA=' + sha]
        : ['--network=none']),
      '--label',
      'org.opencontainers.image.version=' + version,
      '--label',
      'org.opencontainers.image.revision=' + sha,
      '--label',
      'org.opencontainers.image.source=https://github.com/' +
        (process.env.GITHUB_REPOSITORY ?? 'mattholy/craftverse'),
      '-t',
      tag,
      server ? '.' : context,
    )
    const info = JSON.parse(docker('image', 'inspect', tag))[0]
    const id = info.Id
    if (server) await checkServer(id)
    else await checkContainer(id, 8080, checkClient)

    const file = role + '.tar'
    const path = join(output, file)
    docker('save', '-o', path, tag)
    const index = JSON.parse(execFileSync('tar', ['-xOf', path, 'index.json']))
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
  writeFileSync(join(output, 'images.json'), JSON.stringify(images, null, 2))
} finally {
  rmSync(context, { recursive: true, force: true })
}
