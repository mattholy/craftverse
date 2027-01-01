// Exercise the normal encrypted local handoff and signed joins from distinct origins.
// All identities, worlds, server credentials and TLS material are disposable.
import { chromium, expect as assertions } from '@playwright/test'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { once } from 'node:events'
import { mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { library } from '../game/client/library.ts'
import { openPause, ensureCharacter, simulateLock, start } from '../tests/play-helpers.js'
import { panelClient } from './panel-test-client.mjs'

const expect = assertions.configure({ timeout: 20000 })
const { preview, build } = createRequire(import.meta.resolve('../game/client/package.json'))('vite')
const local = 'world fixture only'
const fresh = 'independent local fixture'
const remote = 'portable fixture only'
const click = (parent, name) => parent.getByRole('button', { name, exact: true }).click()
const active = (page) => page.locator('.card[data-current=true]')
export const give = (form) =>
  form.locator('li').filter({ hasNotText: /#0\b/ }).locator('.give').click()

// Serve only a blank page on a third, unlisted port. The pinned WebTransport
// connection is real and must fail before the application handshake.
async function refuseOtherOrigin(browser, game) {
  const page = await browser.newPage()
  const url = 'https://127.0.0.1/'
  await page.route(url, (route) =>
    route.fulfill({ contentType: 'text/html', body: '<!doctype html>' }),
  )
  await page.goto(url)
  const allowed = await page.evaluate(async (address) => {
    const [url, pin] = address.split('#')
    const value = Uint8Array.from(pin.match(/../g), (b) => parseInt(b, 16))
    const connection = new globalThis.WebTransport(url, {
      serverCertificateHashes: [{ algorithm: 'sha-256', value }],
    })
    void connection.closed.catch(() => {})
    try {
      await connection.ready
      connection.close()
      return true
    } catch {
      return false
    }
  }, game)
  await page.close()
  expect(allowed).toBe(false)
}

async function guestStorage(page) {
  return page.evaluate(async () => {
    const root = await globalThis.navigator.storage.getDirectory()
    const entries = []
    for await (const name of root.keys()) entries.push(name)
    const indexes = (await globalThis.indexedDB.databases()).map((db) => db.name)
    return { entries: entries.sort(), indexes: indexes.sort() }
  })
}

async function transfer(from, to) {
  await ensureCharacter(from)
  await from.locator('.identity-link').click()
  await click(to, '登录')
  await Promise.all([from, to].map((p) => p.context().setOffline(true)))
  try {
    const short = await active(from).locator('small').first().innerText()
    await click(active(from), '导出')
    const gpg = await from.locator('.fingerprint').innerText()
    await from.getByLabel('本地口令').fill(local)
    await from.getByLabel('导出口令').fill(remote)
    await from.getByLabel('确认口令').fill(remote)
    const [file] = await Promise.all([
      from.waitForEvent('download'),
      click(from, '确认并下载角色包'),
    ])
    expect(file.suggestedFilename()).toBe(short + '.cvidentity')
    const chunks = []
    for await (const chunk of await file.createReadStream()) chunks.push(chunk)
    await click(to, '导入角色')
    await to.locator('input[type=file]').setInputFiles({
      name: file.suggestedFilename(),
      buffer: Buffer.concat(chunks),
      mimeType: 'application/octet-stream',
    })
    await to.getByLabel('导出口令').fill(remote)
    await to.getByLabel('新本地口令').fill(fresh)
    await to.getByLabel('确认口令').fill(fresh)
    await click(to, '解锁并预览')
    await expect(to.locator('.fingerprint')).toHaveText(gpg)
    await click(to, '确认导入')
    await expect(active(to).locator('small').first()).toHaveText(short)
    await file.delete()
    await Promise.all([from, to].map((p) => click(p, '返回')))
  } finally {
    await Promise.all([from, to].map((p) => p.context().setOffline(false)))
  }
  await to.reload()
  await expect(to.getByRole('button', { name: '多人游戏', exact: true })).toBeEnabled()
}

// Compare the full public key and the guest-visible world, position, receipts and every slot.
export async function state(form) {
  return form.evaluate((el) => {
    const { eye, scope, last } = el.querySelector('.replica').dataset
    const store = globalThis.localStorage
    const [key] = JSON.parse(store.getItem('craftverse.visit.multiplayer'))
    const prefix = 'craftverse.visit.['
    const worlds = Object.keys(store)
      .filter((k) => k.startsWith(prefix))
      .sort()
    const bag = Array.from(el.querySelectorAll('.gift option'), (o) => o.textContent)
    return { key, worlds, eye, scope, last, bag }
  })
}

async function move(form) {
  const view = form.locator('.replica')
  const before = (await state(form)).eye
  await view.locator('canvas').focus()
  await form.page().keyboard.down('KeyD')
  try {
    await expect
      .poll(async () => (await state(form)).eye.split(',')[2])
      .not.toBe(before.split(',')[2])
  } finally {
    await form.page().keyboard.up('KeyD')
  }
  // Wait until all movement inputs have aged out and the final position has settled.
  const tick = Number(await view.getAttribute('data-tick'))
  await expect
    .poll(async () => Number(await view.getAttribute('data-tick')))
    .toBeGreaterThan(tick + 12)
  const settled = (await state(form)).eye
  expect(settled).not.toBe(before)
}

async function session({ first, next, peer, owner, address, checkTakeover }) {
  const room = !!owner
  const label = room ? 'WebRTC room' : 'WebTransport server'
  const count = room ? 3 : 2
  const storage = () => Promise.all([first, next, peer].map(guestStorage))
  const initial = await storage()
  async function enter(page) {
    await click(page, '多人游戏')
    if (room) await click(page, '好友房间')
    const form = page.locator(room ? '.invitation' : '.server')
    await form.getByLabel(room ? '邀请码' : '本机开发服地址').fill(address)
    return form
  }
  async function joinGame(form, mode = 'enter') {
    await form.locator('input[type=password]').fill(form.page() === next ? fresh : local)
    await form.getByRole('checkbox').setChecked(mode === 'takeover')
    await click(form, room ? '加入房间' : '加入开发服')
    if (mode === 'denied') {
      await expect(form.getByRole('status')).toContainText('已在线')
      return
    }
    if (room) {
      await owner.locator('.admit').getByText('允许建造').click()
    }
    await expect(form.locator('.replica canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
    await expect(form.locator('.gift')).toBeVisible()
  }
  async function leave(form) {
    if (await form.locator('.replica').count()) {
      await click(form, room ? '离开房间' : '离开服务器')
      await expect(form.locator('.replica')).toHaveCount(0)
    }
    await form.page().locator('[data-back]').click()
    await expect(form.page().locator('.home')).toBeVisible()
  }
  const a = await enter(first)
  const b = await enter(next)
  const c = await enter(peer)
  await joinGame(a)
  await joinGame(c)
  await expect(a.locator('li')).toHaveCount(count)
  const before = await state(a)
  expect(before.key).not.toBe((await state(c)).key)
  // The room owner is #0, the first player is also the first remote recipient on the server.
  await give(c)
  await expect(c.locator('.receipt')).toHaveAttribute('data-result', 'ok')
  await expect.poll(async () => (await state(a)).bag).not.toEqual(before.bag)
  await move(a)
  const saved = await state(a)
  expect(saved.worlds).toHaveLength(room ? 2 : 1)
  await leave(a)
  await expect(c.locator('li')).toHaveCount(count - 1)
  await joinGame(b)
  await expect.poll(() => state(b)).toEqual(saved)
  await expect(c.locator('li')).toHaveCount(count)
  console.log(
    label,
    'offline identity transfer and cross-origin recovery of key, world, position and inventory OK',
  )
  if (checkTakeover)
    await checkTakeover({ first, b, c, room, label, count, enter, joinGame, leave, saved, local })
  await leave(c)
  await leave(b)
  expect(await storage()).toEqual(initial)
}

export async function verifyIdentity(checkTakeover) {
  const tmp = mkdtempSync(join(tmpdir(), 'cv-online-identity-'))
  const browsers = []
  const sockets = new Set()
  let site, host
  try {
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
    const config = {
      root: resolve('game/client'),
      logLevel: 'error',
      build: { outDir: join(tmp, 'site') },
    }
    await build(config)
    site = await preview({
      ...config,
      preview: {
        host: '127.0.0.1',
        port: 0,
        https: { key: readFileSync(join(tmp, 'key.pem')), cert },
      },
    })
    site.httpServer.on('connection', (socket) => {
      sockets.add(socket)
      socket.once('close', () => sockets.delete(socket))
    })
    // Both sites share the unmodified Vite signaling broker. Storage and browser contexts differ.
    const port = site.httpServer.address().port
    const source = 'https://127.0.0.1:' + port
    const destination = 'https://localhost:' + port
    host = spawn('target/release/craftverse-server', ['--serve'], {
      env: {
        ...process.env,
        CV_ORIGIN: [source, destination].join(','),
        CV_BIND: '127.0.0.1',
        CV_PANEL_BIND: '127.0.0.1',
        CV_PANEL_PORT: '0',
        CV_PANEL_URL: undefined,
        CV_ROLE: 'builder',
        CV_WORLD_DIR: join(tmp, 'world'),
        CV_ADMIN_DIR: join(tmp, 'admin'),
      },
      stdio: ['pipe', 'pipe', 'inherit'],
    })
    host.stdin.end(JSON.stringify(library(process.cwd(), process.env.CV_GAME_CONFIG).default))
    const { game, bootstrap, api } = await panelClient(host)
    await bootstrap()
    const { id } = await api('create', {
      name: 'Identity',
      seed: '42',
      mode: 'creative',
      profile: 'default',
      mods: [],
      resources: [],
    })
    await api('start', { id })
    async function browser(channel) {
      const instance = await chromium.launchServer({
        host: '127.0.0.1',
        channel,
        args: ['--ignore-certificate-errors-spki-list=' + pin],
      })
      browsers.push(instance)
      const child = instance.process()
      child.once('exit', () => {
        for (const p of child.stdio) p?.destroy()
      })
      return chromium.connect(instance.wsEndpoint())
    }
    const chrome = await browser('chromium')
    const edge = await browser('msedge')
    await refuseOtherOrigin(chrome, game)
    async function tab(browser, baseURL) {
      const page = await browser.newPage({ baseURL, locale: 'zh-CN' })
      page.setDefaultTimeout(20000)
      await page.goto('/')
      await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
      return page
    }
    const first = await tab(chrome, source)
    const next = await tab(edge, destination)
    const peer = await tab(chrome, source)
    await ensureCharacter(peer)
    await transfer(first, next)
    const clients = { first, next, peer, checkTakeover }
    await session({ ...clients, address: game })
    const owner = await tab(chrome, source)
    await simulateLock(owner)
    await start(owner)
    await openPause(owner)
    await owner.locator('.multiplayer-settings').click()
    await owner.locator('.share').click()
    const address = await owner.locator('.room-code').innerText()
    await session({ ...clients, owner, address })
    await owner.keyboard.press('Escape')
    await click(owner, '保存并返回主菜单')
    await expect(owner.locator('.home')).toBeVisible()
  } finally {
    if (host && host.exitCode === null && host.signalCode === null) {
      const stopped = once(host, 'exit')
      host.kill()
      await stopped
    }
    for (const socket of sockets) socket.destroy()
    await site?.close()
    await Promise.all(browsers.map((instance) => instance.close()))
    rmSync(tmp, { recursive: true, force: true })
  }
}

if (import.meta.main) await verifyIdentity()
