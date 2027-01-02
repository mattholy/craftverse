import { mockDist } from './github-fixture.mjs'
import { checkRoomPath, checkRoomPacks } from './room-checks.mjs'
import { coastOrders, rejectedOrders } from './guest-orders.mjs'
import { guestPanels } from './guest-panels.mjs'
import { isolated, roomTravel, separate } from './guest-travel.mjs'
import { skyline } from './guest-skyline.mjs'
import { weakNetwork } from './weak-network.mjs'
import { chromium, expect as assertions } from '@playwright/test'
import { execFileSync, spawn } from 'node:child_process'
import { createHash, X509Certificate } from 'node:crypto'
import { globSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createRequire } from 'node:module'
import { once } from 'node:events'
import { tmpdir } from 'node:os'
import { join, resolve } from 'node:path'
import { panelClient } from './panel-test-client.mjs'
import { filesFor, packBytes } from './panel-fixtures.mjs'
import { panelMembers } from './panel-members.mjs'
import { library } from '../game/client/library.ts'
import {
  ensureCharacter,
  openWorldList,
  selectWorld,
  openPause,
  start as single,
  simulateLock,
} from '../tests/play-helpers.js'

const expect = assertions.configure({ timeout: 15000 })
const { preview, build } = createRequire(import.meta.resolve('../game/client/package.json'))('vite')
const tmp = mkdtempSync(join(tmpdir(), 'cv-local-'))
const sockets = new Set()
const browsers = []
let site
let host
async function stopHost() {
  if (!host || host.exitCode !== null || host.signalCode !== null) return
  const stopped = once(host, 'exit')
  host.kill()
  await stopped // The previous process holds the world and management directory locks.
}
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
  const config = {
    logLevel: 'error',
    root: resolve('game/client'),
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
  const origin = 'https://127.0.0.1:' + site.httpServer.address().port
  const games = library(process.cwd(), 'tests/fixtures/games.json')
  const passwords = new Map()
  let api, panelOrigin, panelPassword
  async function start(profile, mode = 'creative') {
    await stopHost()
    host = spawn('target/release/craftverse-server', ['--serve'], {
      env: {
        ...process.env,
        CV_ORIGIN: origin,
        CV_PANEL_PORT: '0',
        CV_PANEL_URL: undefined,
        CV_BIND: '127.0.0.1',
        CV_PANEL_BIND: '127.0.0.1',
        CV_ADMIN_DIR: join(tmp, 'world-' + profile, '.cv-admin'),
        CV_ROLE: 'builder',
        CV_WORLD_DIR: join(tmp, 'world-' + profile),
      },
      stdio: ['pipe', 'pipe', 'inherit'],
    })
    host.stdin.end(JSON.stringify(games[profile]))
    const panel = await panelClient(host, !passwords.has(profile))
    if (passwords.has(profile)) await panel.api('login', { password: passwords.get(profile) })
    else passwords.set(profile, await panel.bootstrap())
    const status = await panel.api('status')
    expect(status.active).toBeNull()
    api = panel.api
    if (profile === 'default') {
      expect(status.worlds).toHaveLength(0)
      panelOrigin = panel.origin
      panelPassword = passwords.get(profile)
    } else {
      const world =
        status.worlds[0] ??
        (await panel.api('create', {
          name: profile,
          seed: '42',
          profile: 'default',
          mode,
          mods: [],
          resources: [],
        }))
      await panel.api('start', { id: world.id })
    }
    return panel.game
  }
  const address = await start('default')
  async function storage(page) {
    return page.evaluate(async () => {
      const files = []
      const dir = await globalThis.navigator.storage.getDirectory()
      for await (const [key, handle] of dir.entries())
        files.push([key, handle.kind, handle.kind === 'file' ? (await handle.getFile()).size : 0])
      const indexes = (await globalThis.indexedDB.databases()).map((db) => db.name).sort()
      const cached = []
      for (const name of await globalThis.caches.keys()) {
        const cache = await globalThis.caches.open(name)
        for (const req of await cache.keys()) cached.push(req.url)
      }
      const preferences = Object.keys(globalThis.localStorage)
        .filter((k) => !k.startsWith('craftverse.visit.'))
        .sort()
      return {
        files: files.sort(),
        indexes,
        cached: cached.sort(),
        preferences,
        authorized: globalThis.directoryCalls,
      }
    })
  }
  const clients = []
  for (const channel of ['chromium', 'msedge']) {
    // Own the browser process so an inherited Edge debug pipe cannot keep the runner alive.
    const instance = await chromium.launchServer({
      host: '127.0.0.1',
      channel,
      args: ['--ignore-certificate-errors-spki-list=' + pin],
    })
    browsers.push(instance)
    const child = instance.process()
    // Playwright waits for "close", which includes inherited stdio handles.
    child.once('exit', () => {
      for (const pipe of child.stdio) pipe?.destroy()
    })
    const browser = await chromium.connect(instance.wsEndpoint())
    const context = await browser.newContext({
      baseURL: origin,
      locale: channel === 'chromium' ? 'zh-CN' : 'en-US',
    })
    context.setDefaultTimeout(12000)
    await context.addInitScript(weakNetwork)
    await context.addInitScript(() => {
      globalThis.directoryCalls = 0
      globalThis.showDirectoryPicker = async () => {
        globalThis.directoryCalls++
        throw new Error()
      }
    })
    const page = await context.newPage()
    page.on('pageerror', (e) => console.error(e.message))
    await page.goto(origin + '/')
    await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready', { timeout: 15000 })
    await ensureCharacter(page)
    await page.getByRole('button', { name: /^(多人游戏|Multiplayer)$/ }).click()
    const form = page.locator('.server')
    const rooms = page.getByRole('button', { name: /好友房间|Friend room/ })
    await rooms.click()
    await expect(page.getByLabel(/邀请码|Invitation code/)).toBeEnabled()
    await expect(form).toHaveCount(0)
    await page.getByRole('button', { name: /独立服务器|Dedicated server/ }).click()
    if (process.env.CV_CAPTURE) await page.screenshot({ path: 'dist/p16/' + channel + '.png' })
    const check = async (value, result) => {
      await form.getByLabel(/本机开发服地址|Local server address/).fill(value)
      await form.getByRole('button', { name: /检测连接|Test connection/ }).click()
      await expect(form.getByRole('status')).toHaveText(result, { timeout: 15000 })
    }
    clients.push({ page, check, form, storage: await storage(page) })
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
    await check(address, /没有启用的世界|no world is active/i)
    console.log(channel, browser.version(), origin, host.pid, 'stream + datagram OK')
  }
  async function joinServer(form, password = 'world fixture only') {
    await form.locator('input[type=password]').fill(password)
    await form.getByRole('button', { name: /加入开发服|Join server/ }).click()
    await expect(
      form.locator('li').first().or(form.locator('input[type=password]:enabled')),
    ).toBeVisible()
    if (await form.locator('input[type=password]:enabled').count())
      console.log('Admission response', await form.getByRole('status').innerText())
  }
  const [{ page, check, form }, other] = clients
  async function walk(form) {
    const view = form.locator('.replica')
    const canvas = view.locator('canvas')
    await expect(canvas).toHaveAttribute('data-tiles', /^[1-9]/, { timeout: 12000 })
    await form.page().evaluate(() => {
      globalThis.weak = true
    })
    await expect(view.locator('.network')).toHaveAttribute('data-loss', /^[1-9]/, {
      timeout: 10000,
    })
    await expect(view).toHaveAttribute('data-far', /^[1-9]/)
    const before = await view.getAttribute('data-eye')
    await canvas.focus()
    await form.page().keyboard.down('KeyD')
    await expect(view).not.toHaveAttribute('data-eye', before, { timeout: 5000 })
    await form.page().keyboard.up('KeyD')
    await form.page().keyboard.press('Escape')
    const menu = form.page().getByRole('dialog')
    await expect(menu).toBeVisible()
    const tick = await view.getAttribute('data-tick')
    await expect(view).not.toHaveAttribute('data-tick', tick)
    await menu.locator('[data-back]').click()
    await expect(canvas).toBeFocused()
    console.log(await view.locator('.network').innerText())
    await form.page().evaluate(() => {
      globalThis.weak = false
    })
    console.log(
      'Moved',
      before,
      await view.getAttribute('data-eye'),
      await canvas.getAttribute('data-tiles'),
    )
  }
  // Keep one live panel open across real player events, without status requests.
  const monitor = await page.context().newPage()
  await monitor.goto(panelOrigin)
  await monitor.getByLabel('服务器密码').fill(panelPassword)
  await monitor.getByRole('button', { name: '登录', exact: true }).click()
  const online = monitor.locator('.metrics .stat b').first()
  await expect(online).toHaveText('0')
  const peers = form.locator('li')
  // Keep the game tab active while the monitor passively follows SSE.
  await page.bringToFront()
  await joinServer(form, 'invalid password')
  await expect(form.getByRole('status')).toContainText('无法解锁')
  async function waitForWorld() {
    await form.locator('input[type=password]').fill('world fixture only')
    await form.getByRole('button', { name: '加入开发服' }).click()
    await expect(form.getByRole('status')).toContainText('没有启用的世界')
    await expect(form.locator('.replica')).toHaveCount(0)
    await expect(online).toHaveText('0')
  }
  await waitForWorld()
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(page.locator('.home')).toBeVisible()
  await page.getByRole('button', { name: '多人游戏' }).click()
  await form.getByLabel('本机开发服地址').fill(address)
  await waitForWorld()
  const home = await api('create', {
    name: 'Home',
    seed: '42',
    mode: 'creative',
    profile: 'default',
    mods: [],
    resources: [],
  })
  await expect(form.getByRole('status')).toContainText('没有启用的世界')
  await api('start', { id: home.id })
  await expect(peers).toHaveCount(1)
  await expect(online).toHaveText('1')
  await other.check(address, /round trips succeeded/)
  async function dig(form) {
    await form.getByRole('button', { name: /^(Dig|挖掘)$/ }).click()
    await expect(form.locator('.receipt')).toHaveAttribute('data-result', 'ok')
  }
  await dig(form)
  await expect(page.locator('.last-character')).toContainText('River')
  await expect(page.getByRole('button', { name: '好友房间' })).toBeDisabled()
  await joinServer(other.form)
  await expect(peers).toHaveCount(2)
  await expect(other.form.locator('li')).toHaveCount(2)
  await expect(peers).toHaveText([/River（你）/, /River ·/])
  async function chat(from, to) {
    await from.locator('.chat input').fill('Hello 你好 <b>剥离标签</b>')
    await from.locator('.chat input').press('Enter')
    await expect(to.locator('.chat .log')).toContainText('Hello 你好 <b>剥离标签</b>')
    await expect(to.locator('.chat b')).toHaveCount(0)
  }
  await chat(form, other.form)
  await expect(online).toHaveText('2')
  await expect(monitor.locator('.feeds')).toContainText('Hello 你好 <b>剥离标签</b>')
  async function agree() {
    await expect
      .poll(
        async () => {
          const a = await form.locator('.replica').getAttribute('data-sum')
          const b = await other.form.locator('.replica').getAttribute('data-sum')
          return !!a && a === b
        },
        { timeout: 16000 },
      )
      .toBe(true)
  }
  await agree()
  // Install an independent root with a digest absent from both browser builds.
  // Enter it without reusing the old transport, old chat or old order counters.
  const pack = 'tests/fixtures/packs/salt-coast'
  const sourceFiles = Object.fromEntries(
    globSync('**/*.json', { cwd: pack }).map((path) => [
      path,
      readFileSync(join(pack, path), 'utf8'),
    ]),
  )
  delete sourceFiles['manifest.json']
  // The panel and both clients must agree on the same digest when the
  // package supplies a general default language and partial translations.
  sourceFiles['localization/zh.json'] = sourceFiles['localization/zh-CN.json']
  sourceFiles['localization/zh-CN.json'] = JSON.stringify({ action_pack: '海岸背包' })
  sourceFiles['localization/en.json'] = sourceFiles['localization/en-US.json']
  delete sourceFiles['localization/en-US.json']
  const files = filesFor(
    'coast',
    { type: ['mod'], default_locale: 'zh', name: { zh: '海岸', en: 'Test coast' } },
    sourceFiles,
  )
  await api('install', { files })
  const second = await api('create', {
    name: 'Coast',
    seed: '71',
    mode: 'creative',
    profile: 'mod-coast@1.0.0',
    mods: [],
    resources: [],
  })
  const original = await form.locator('.bag').innerText()
  await api('start', { id: second.id })
  await expect(form.getByRole('status')).toContainText('正在切换世界')
  // A server-local package is named, never delivered over WebTransport.
  const upload = (entry, files) =>
    entry.locator('input[accept=".cvpack"]').setInputFiles({
      name: 'example.cvpack',
      mimeType: 'application/octet-stream',
      buffer: packBytes(files),
    })
  for (const guest of [form, other.form]) {
    const entry = guest.locator('[data-pack="coast"]')
    await expect(entry).toContainText(/索取|server owner/)
    await expect(entry.locator('.source')).toHaveCount(0)
    await expect(guest.locator('.replica')).toHaveCount(0)
  }
  await expect(online).toHaveText('0')
  expect(await storage(other.page)).toEqual(other.storage)
  const local = form.locator('[data-pack="coast"]')
  await upload(local, { ...files, 'game.json': files['game.json'] + ' ' })
  await expect(local.getByRole('alert')).toContainText('安装失败')
  await expect(online).toHaveText('0')
  for (const guest of [form, other.form]) await upload(guest.locator('[data-pack="coast"]'), files)
  other.storage.indexes.push('craftverse-multiplayer-packs')
  other.storage.indexes.sort()
  for (const guest of [form, other.form]) {
    await expect(guest.locator('.replica')).toHaveAttribute('data-scope', 'coast:world:inlet')
    await expect(guest.locator('.replica')).toHaveAttribute('data-last', '0')
    await expect(guest.locator('.chat .log')).toBeEmpty()
    await expect(guest.locator('li')).toHaveCount(2)
  }
  await expect(form.locator('.bag')).not.toHaveText(original)
  // Change only visual packages. A matching gameplay catalog must not
  // bypass these requirements, even for already admitted players.
  const shader = filesFor(
    'glow',
    { type: ['resource'], resources: ['shader'], name: 'Glow' },
    {
      'resources/effects.json': JSON.stringify({
        passes: [{ op: 'bloom', input: 'color', output: 'glow' }],
      }),
    },
  )
  const source = 'https://github.com/example/packs'
  const requestLogs = []
  for (const guest of [form, other.form]) {
    requestLogs.push(
      await mockDist(guest.page(), 'example/packs', 'glow', '1.0.0', packBytes(shader), '2.0.0'),
    )
  }
  const requests = () => requestLogs.flat()
  const paint = (id, color) =>
    filesFor(
      id,
      { type: ['resource'], resources: ['textures'] },
      {
        'resources/resource.json': JSON.stringify({
          id: id + ':resource:paint',
          version: '1.0.0',
          colors: { 'coast:block:crust': color },
        }),
      },
    )
  const top = paint('sunrise', [222, 99, 11])
  const bottom = paint('dusk', [22, 19, 55])
  await api('install', { files: top })
  await api('install', { files: bottom })
  await api('install', { files: shader, github: source })
  const change = async (resources) => {
    const previous = (await api('status')).worlds.find((w) => w.id === second.id)
    const { id, name, profile, mods } = previous
    expect(profile).toBe('mod-coast@1.0.0')
    const shaders = ['glow@1.0.0']
    await api('edit', { id, previous, name, profile, mods, resources, shaders })
    expect((await api('status')).worlds.find((w) => w.id === id)).toMatchObject({
      profile,
      resources,
      shaders,
    })
  }
  const layers = ['dusk:resource:paint@1.0.0', 'sunrise:resource:paint@1.0.0']
  await change(layers)
  for (const guest of [form, other.form]) {
    await expect(guest.locator('.requirements article')).toHaveCount(3)
    await expect(guest.locator('.source')).toHaveText(source)
    await expect(guest.locator('.replica')).toHaveCount(0)
  }
  expect(requests()).toHaveLength(0)
  await expect(online).toHaveText('0')
  await form.getByRole('button', { name: '取消连接' }).click()
  await expect(form.locator('.requirements')).toHaveCount(0)
  expect(requests()).toHaveLength(0)
  await form.getByRole('button', { name: '检测连接' }).click()
  await expect(form.locator('.requirements article')).toHaveCount(3)
  const glow = (guest) => guest.locator('[data-shader="glow"]').getByRole('slider')
  await glow(form).fill('35')
  await expect(glow(other.form)).toHaveValue('50')
  for (const guest of [form, other.form]) {
    await upload(guest.locator('[data-pack="sunrise:resource:paint"]'), top)
    await expect(guest.locator('[role="status"]')).toContainText('2')
    await upload(guest.locator('[data-pack="dusk:resource:paint"]'), bottom)
    await expect(guest.locator('[role="status"]')).toContainText('1')
    await guest.locator('[data-pack="glow"] button').click()
  }
  await expect(form.getByRole('status')).toContainText('双向连通')
  await form.locator('.shader-preferences summary').click()
  await expect(glow(form)).toHaveValue('35')
  await glow(form).fill('25')
  await joinServer(form)
  const readOnlyBloom = async (guest) => {
    await expect(
      guest.locator(
        '.active-packs input, .active-packs select, .active-packs button, .shader-preferences',
      ),
    ).toHaveCount(0)
    await expect(guest.locator('.active-packs .bloom-strength')).toContainText(
      guest === form ? '25%' : '50%',
    )
  }
  for (const guest of [form, other.form]) {
    await expect(guest.locator('.replica')).toHaveAttribute('data-scope', 'coast:world:inlet')
    await guest.locator('.active-packs summary').click()
    await expect(guest.locator('.layers span')).toHaveText([/sunrise/, /dusk/, /默认|Default/])
    await readOnlyBloom(guest)
    const canvas = guest.locator('.replica canvas')
    await expect(canvas).toHaveAttribute('data-tiles', /^[1-9]/)
    expect(await canvas.evaluate((el) => el.getContext('webgl2').getError())).toBe(0)
  }
  await change([...layers].reverse())
  for (const guest of [form, other.form]) {
    await expect(guest.locator('.layers span')).toHaveText([/dusk/, /sunrise/, /默认|Default/])
    await guest.locator('.active-packs summary').click()
    await readOnlyBloom(guest)
    await expect(guest.locator('li')).toHaveCount(2)
  }
  expect(requests().filter((p) => p.endsWith('.cvpack?ref=dist'))).toHaveLength(2)
  expect(requests()).not.toContain('releases/latest')
  console.log(
    'Required local and GitHub cvpacks, explicit consent, live priority updates, independent bloom and cached rejoin OK',
  )
  await api('stop', { id: second.id })
  await expect(form.getByRole('status')).toContainText('没有启用的世界')
  await expect(other.form.getByRole('status')).toContainText('No world is active')
  await expect(online).toHaveText('0')
  await api('start', { id: home.id })
  await expect(form.locator('.replica')).toHaveAttribute('data-scope', 'craftverse:world:overworld')
  await expect(form.locator('.replica')).toHaveAttribute('data-last', '1')
  await expect(form.locator('.bag')).toHaveText(original)
  await expect(peers).toHaveCount(2)
  await agree()
  console.log(
    'Idle player cancelled or automatically joined; two players switched roots and restored isolated progress',
  )
  await other.form.getByRole('button', { name: 'Place', exact: true }).click()
  await expect(other.form.locator('.receipt')).toHaveAttribute('data-result', 'ok')
  await expect(other.form.locator('.replica')).toHaveAttribute('data-last', '1')
  await agree()
  const ownBag = await form.locator('.bag').innerText()
  const oldBag = await other.form.locator('.bag').innerText()
  await form.locator('.give').click()
  await expect(form.locator('.replica')).toHaveAttribute('data-last', '2')
  await expect(other.form.locator('.bag')).not.toHaveText(oldBag, { timeout: 12000 })
  console.log('Both clients reconstructed the host surface and transferred an item')
  await expect(form.locator('.bag')).not.toHaveText(ownBag)
  await rejectedOrders(form)
  await walk(form)
  async function travel(form, to) {
    const name = 'craftverse:world:' + to
    await form.getByRole('button', { name, exact: true }).click({ timeout: 16000 })
    await expect(form.locator('.replica')).toHaveAttribute('data-scope', name, { timeout: 12000 })
    await expect(form.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/, { timeout: 12000 })
  }
  await separate(form, other.form, travel, 1)
  const duplicate = await page.context().newPage()
  await duplicate.goto(origin + '/')
  await duplicate.getByRole('button', { name: '多人游戏' }).click()
  const extra = duplicate.locator('.server')
  await extra.getByLabel(/本机开发服地址|Local server address/).fill(address)
  await joinServer(extra)
  await expect(extra.getByRole('status')).toContainText('已在线')
  await expect(peers).toHaveCount(2)
  await extra.getByRole('checkbox').check()
  await joinServer(extra)
  await expect(extra.locator('li')).toHaveCount(2)
  await expect(peers).toHaveCount(0)
  await form.getByRole('checkbox').check()
  await joinServer(form)
  await expect(peers).toHaveCount(2)
  await expect(extra.locator('li')).toHaveCount(0)
  await isolated(form, 'end')
  await duplicate.close()
  await panelMembers({ page, form, other, joinServer, api })
  await other.form.getByRole('button', { name: 'Leave server' }).click()
  await expect(peers).toHaveCount(1)
  await joinServer(other.form)
  await expect(peers).toHaveCount(2)
  await isolated(other.form, 'nether')
  await isolated(form, 'end')
  console.log('Dedicated guests restored isolated dimensions after takeover and reconnect')
  await other.form.getByRole('button', { name: 'Leave server' }).click()
  await expect(peers).toHaveCount(1)
  await form.getByRole('button', { name: '离开服务器' }).click()
  await expect(form.getByRole('status')).toContainText('已断开')
  await expect(online).toHaveText('0')
  await monitor.close()
  console.log('Panel followed live joins, player chat and departures')
  console.log(
    'Distinct keys with identical names, wrong password, duplicate joins, leave, rejoin and tab close OK',
  )

  expect(await storage(other.page)).toEqual(other.storage)
  console.log('Only the explicitly installed multiplayer library changed guest storage')
  const profile = async (name) =>
    page.evaluate((name) => globalThis.history.replaceState(null, '', '?profile=' + name), name)
  await profile('missing')
  await check(address, /缺少所需/)
  await profile('coast')
  await check(address, /缺少所需/)
  const coast = await start('coast')
  await check(coast, /双向连通/)
  await joinServer(form)
  const coastSums = await coastOrders(form, dig)
  await skyline(form, origin, coast)
  await walk(form)
  await form.getByRole('button', { name: '离开服务器' }).click()
  await expect(peers).toHaveCount(0)
  const restarted = await start('coast')
  await check(restarted, /双向连通/)
  await joinServer(form)
  await expect(form.locator('.replica')).toHaveAttribute('data-last', '2')
  await form.getByRole('button', { name: '离开服务器' }).click()
  await expect(peers).toHaveCount(0)
  console.log('Coast receipt recovered after process restart')
  const bay = await start('bay')
  await profile('reverse')
  await check(bay, /映射不一致/)
  await profile('bay')
  await check(bay, /双向连通/)
  await joinServer(form)
  await expect(peers).toHaveCount(1)
  await page.getByRole('button', { name: '断开并返回' }).click()
  await expect(page.locator('.home')).toBeVisible()
  console.log('Hosting a local world')
  page.on('response', (r) => {
    if (r.url().endsWith('__cv_room') && !r.ok()) console.error(r.status())
  })
  await simulateLock(page)
  await single(page)
  await openPause(page)
  await page.locator('.multiplayer-settings').click()
  await page.locator('.share').click()
  const code = page.locator('.room-code')
  await expect(code)
    .toBeVisible({ timeout: 10000 })
    .catch(async (e) => {
      console.error(await page.locator('.session').innerText())
      throw e
    })
  let invitation = await code.innerText()
  await other.page.getByRole('button', { name: 'Friend room' }).click()
  const guest = other.page.locator('.invitation')
  async function joinRoom() {
    await guest.getByLabel('Invitation code').fill(invitation)
    await guest.locator('input[type=password]').fill('world fixture only')
    await guest.getByRole('button', { name: 'Join room' }).click()
  }
  async function guestProfile(name) {
    await other.page.evaluate(
      (name) => globalThis.history.replaceState(null, '', '?profile=' + name),
      name,
    )
  }
  await checkRoomPath(guest, joinRoom)
  await guestProfile('coast')
  await joinRoom()
  await expect(guest.getByRole('status')).toContainText(/pack/i, { timeout: 20000 })
  await guestProfile('default')
  await joinRoom()
  const admit = page.locator('.admit')
  await expect(admit)
    .toBeVisible({ timeout: 20000 })
    .catch(async (e) => {
      console.error(await guest.innerText())
      throw e
    })
  await admit.getByText('拒绝').click()
  await expect(guest.getByRole('status')).toContainText('did not approve')
  await joinRoom()
  await admit.getByText('允许建造').click({ timeout: 20000 })
  await expect(guest.locator('li')).toHaveCount(2)
  await chat(guest, page)
  await expect(guest.locator('.replica')).toHaveAttribute('data-sum', /[0-9]+/)
  const initialSurface = await guest.locator('.replica').getAttribute('data-sum')
  await dig(guest)
  await expect(guest.locator('.replica')).not.toHaveAttribute('data-sum', initialSurface)
  await rejectedOrders(guest)
  await walk(guest)
  await roomTravel({ origin, invitation, guest, admit, travel })
  const roomPose = guest.locator('.replica')
  await expect(roomPose).toHaveAttribute('data-last', '6')
  await expect(roomPose).toHaveAttribute('data-scope', 'craftverse:world:end')
  await guest.getByRole('button', { name: 'Leave room' }).click()
  await expect(roomPose).toHaveCount(0)
  await joinRoom()
  await admit.getByText('允许建造').click({ timeout: 20000 })
  await expect(roomPose).toHaveAttribute('data-last', '6')
  await expect(roomPose).toHaveAttribute('data-scope', 'craftverse:world:end')
  await isolated(guest, 'end')
  const route = await guest.locator('output').innerText()
  const lanes = await page.evaluate(() => globalThis.lanes)
  for (const name of ['control', 'chunks', 'motion']) {
    expect(lanes[name].count).toBeGreaterThan(0)
    expect(lanes[name].ordered).toBe(name !== 'motion')
    expect(lanes[name].retries).toBe(name === 'motion' ? 0 : null)
  }
  console.log('WebRTC', route, lanes)
  expect(route).toMatch(process.env.CV_RELAY === '1' ? /relay/ : /host/)
  await page.locator('.share').click()
  await expect(guest.locator('li')).toHaveCount(0)
  await joinRoom()
  await expect(guest.getByRole('status')).toContainText('expired', { timeout: 15000 })
  expect(await storage(other.page)).toEqual(other.storage)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: '保存并返回主菜单' }).click()
  await page.getByRole('button', { name: '单人游戏' }).click()
  await page.getByRole('listitem').getByRole('button').click()
  await page.getByText('进入', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await openPause(page)
  await page.locator('.multiplayer-settings').click()
  await page.locator('.share').click()
  await expect(code).toBeVisible()
  invitation = await code.innerText()
  await joinRoom()
  await admit.getByText('允许加入').click({ timeout: 20000 })
  await expect(roomPose).toHaveAttribute('data-scope', 'craftverse:world:end')
  await expect(roomPose).toHaveAttribute('data-last', '6')
  await expect(guest.getByRole('button', { name: 'Dig' })).toHaveCount(0)
  await page.evaluate(() => {
    globalThis.stalled = true
  })
  await expect(roomPose).toHaveCount(0, { timeout: 16000 })
  await page.evaluate(() => {
    globalThis.stalled = false
  })
  await joinRoom()
  await admit.getByText('允许加入').click({ timeout: 20000 })
  await expect(roomPose).toHaveAttribute('data-last', '6')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: '保存并返回主菜单' }).click()
  await expect(roomPose).toHaveCount(0, { timeout: 12000 })
  // A replacement root uses the same room and recovery path, with no base-game data.
  await page.goto(origin + '/?profile=coast')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill('coast')
  await page.getByLabel('种子').fill('42')
  await page.getByText('创建', { exact: true }).click()
  async function coastRoom(owner) {
    const page = owner
    const code = owner.locator('.room-code')
    const admit = owner.locator('.admit')
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing')
    await openPause(page)
    await page.locator('.multiplayer-settings').click()
    await page.locator('.share').click()
    await expect(code).toBeVisible()
    invitation = await code.innerText()
    await guestProfile('coast')
    await joinRoom()
    await admit
      .getByText('允许建造')
      .click({ timeout: 20000 })
      .catch(async (error) => {
        console.error('Coast admission', await guest.getByRole('status').innerText())
        throw error
      })
    await expect(roomPose).toHaveAttribute('data-scope', 'coast:world:inlet')
    await expect(guest.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
  }
  await coastRoom(page)
  expect(await coastOrders(guest, dig)).toEqual(coastSums)
  await skyline(guest, origin, invitation, admit)
  await expect(roomPose).toHaveAttribute('data-last', '2')
  await page.locator('.share').click()
  await expect(roomPose).toHaveCount(0)
  await page.locator('.share').click()
  await expect(code).toBeVisible()
  invitation = await code.innerText()
  await joinRoom()
  await admit.getByText('允许加入').click({ timeout: 20000 })
  await expect(roomPose).toHaveAttribute('data-last', '2')
  // A renderer crash leaves a page-level DevTools session unable to acknowledge detach.
  const crashed = page.waitForEvent('crash')
  void page.goto('chrome://crash').catch(() => {})
  await crashed
  await expect(roomPose).toHaveCount(0, { timeout: 16000 })
  const recovered = await page.context().newPage()
  await page.close()
  await simulateLock(recovered)
  await recovered.goto(origin + '/?profile=coast')
  await selectWorld(recovered, 'coast')
  await recovered.getByText('进入', { exact: true }).click()
  await coastRoom(recovered)
  await expect(roomPose).toHaveAttribute('data-last', '2')
  await recovered.keyboard.press('Escape')
  await recovered.getByRole('button', { name: '保存并返回主菜单' }).click()
  await expect(roomPose).toHaveCount(0)
  console.log('Coast room restored its last checkpoint after a renderer crash')
  await checkRoomPacks({
    origin,
    recovered,
    guest,
    guestProfile,
    connect: async (code) => {
      invitation = code
      await joinRoom()
    },
  })
  await other.page.reload()
  await expect(other.page.locator('footer')).toHaveAttribute('data-state', 'ready')
  expect(await storage(other.page)).toEqual(other.storage)
  console.log('Room guest storage unchanged on leave, host close and refresh')
  const harbor = await start('harbor', 'survival')
  await guestPanels({
    origin,
    address: harbor,
    api,
    joinServer,
    owner: recovered,
    other: other.page,
  })
  await recovered.goto(origin + '/')
  await recovered.evaluate(() => {
    const frame = globalThis.document.createElement('iframe')
    frame.style.cssText = 'position:fixed;inset:0;width:100%;height:100%;z-index:1000;border:0'
    frame.src = '/'
    globalThis.document.body.append(frame)
  })
  const embedded = recovered.frameLocator('iframe')
  const solo = embedded.getByRole('button', { name: '单人游戏' })
  await expect(solo).toBeEnabled()
  await expect(embedded.getByRole('button', { name: '多人游戏' })).toBeDisabled()
  await expect(embedded.getByRole('button', { name: '好友列表' })).toBeDisabled()
  await solo.click()
  await expect(embedded.getByRole('heading', { name: '选择世界' })).toBeVisible()
  console.log('Embedded page kept multiplayer closed and opened single player')
  console.log('Root replacement, add-on, missing dependency and reversed state slots OK')
} catch (error) {
  console.error(error)
  throw error
} finally {
  await stopHost()
  for (const socket of sockets) socket.destroy()
  await site?.close()
  rmSync(tmp, { recursive: true, force: true })
  console.log('Local preview closed')
  await Promise.all(
    browsers.map(async (instance) => {
      const child = instance.process()
      await instance.close()
      expect(child.exitCode !== null || child.signalCode !== null).toBe(true)
      console.log('Browser process exited', child.pid)
    }),
  )
}
