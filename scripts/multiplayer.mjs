import { chromium, expect } from '@playwright/test'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { createInterface } from 'node:readline'
import { library } from '../game/client/library.ts'
import { ensureCharacter } from '../tests/play-helpers.js'

const { preview } = createRequire(import.meta.resolve('../game/client/package.json'))('vite')
const tmp = mkdtempSync(join(tmpdir(), 'cv-local-'))
const browsers = []
let site
let host
try {
  // Trust only the HTTPS page's ephemeral key. WebTransport verifies its own certificate.
  execFileSync(
    'openssl',
    [
      'req',
      '-x509',
      '-newkey',
      'rsa:2048',
      '-nodes',
      '-days',
      '1',
      '-subj',
      '/CN=127.0.0.1',
      '-keyout',
      'key.pem',
      '-out',
      'cert.pem',
    ],
    { cwd: tmp, stdio: 'ignore' },
  )
  const cert = readFileSync(join(tmp, 'cert.pem'))
  const spki = new X509Certificate(cert).publicKey.export({ type: 'spki', format: 'der' })
  const pin = createHash('sha256').update(spki).digest('base64')
  site = await preview({
    root: resolve('game/client'),
    preview: {
      host: '127.0.0.1',
      port: 0,
      https: { key: readFileSync(join(tmp, 'key.pem')), cert },
    },
  })
  const origin = 'https://127.0.0.1:' + site.httpServer.address().port
  host = spawn('target/debug/craftverse-server', ['--serve'], {
    env: { ...process.env, CV_ORIGIN: origin },
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  host.stdin.end(JSON.stringify(library(process.cwd()).default))
  const lines = createInterface({ input: host.stdout })
  const line = (await lines[Symbol.asyncIterator]().next()).value
  const address = line.match(/https:\/\/[^ ]+#[a-f0-9]{64}/)[0]
  for (const channel of ['chromium', 'msedge']) {
    const browser = await chromium.launch({
      channel,
      args: ['--ignore-certificate-errors-spki-list=' + pin],
    })
    browsers.push(browser)
    const page = await browser.newPage({ locale: channel === 'chromium' ? 'zh-CN' : 'en-US' })
    page.on('pageerror', (e) => console.error(e.message))
    page.on('response', (response) => {
      if (response.status() >= 400) console.warn(response.status(), response.url())
    })
    await page.goto(origin + '/')
    await ensureCharacter(page)
    await page.getByRole('button', { name: /^(多人游戏|Multiplayer)$/ }).click()
    const form = page.locator('.server')
    const check = async (value, result) => {
      await form.locator('input').fill(value)
      await form.locator('button').click()
      await expect(form.getByRole('status')).toHaveText(result, { timeout: 15000 })
    }
    await page.evaluate(() => {
      globalThis.savedTransport = globalThis.WebTransport
      globalThis.WebTransport = class {}
    })
    await check(address, /无法连接|Connection failed/)
    await page.evaluate(() => {
      globalThis.WebTransport = globalThis.savedTransport
    })
    await check(address.slice(0, -1), /请使用|Use the full/)
    await check(address.replace(/#.+/, '#' + '00'.repeat(32)), /无法连接|Connection failed/)
    await check(address, /双向连通|round trips succeeded/)
    console.log(channel, browser.version(), origin, host.pid, 'stream + datagram OK')
  }
} finally {
  host?.kill()
  for (const browser of browsers) await browser.close()
  await site?.close()
  rmSync(tmp, { recursive: true, force: true })
}
