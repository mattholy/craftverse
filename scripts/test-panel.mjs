import { strict as assert } from 'node:assert'
import { spawn, spawnSync, execFileSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import {
  mkdtempSync,
  rmSync,
  readFileSync,
  writeFileSync,
  mkdirSync,
  renameSync,
  rmdirSync,
} from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { once } from 'node:events'
import { createServer } from 'node:https'
import { request as upstream } from 'node:http'
import { createServer as reserve } from 'node:net'
import { chromium, expect } from '@playwright/test'
import { serverLibrary } from './server-library.mjs'
import { panelClient } from './panel-test-client.mjs'

const tmp = mkdtempSync(join(tmpdir(), 'cv-panel-'))
const data = serverLibrary(undefined, 'tests/fixtures/games.json')
const password = randomBytes(24).toString('hex')
let child, browser, proxy
const stop = async () => {
  if (child && child.exitCode === null && !child.signalCode) {
    const gone = once(child, 'exit')
    child.kill()
    await gone
  }
}
const start = async (first = true, url = '', port = 0) => {
  await stop()
  const env = {
    ...process.env,
    CV_LANG: 'zh-CN',
    CV_PANEL_PORT: String(port),
    CV_BIND: '127.0.0.1',
    CV_PANEL_BIND: '127.0.0.1',
    CV_WORLD_DIR: tmp,
  }
  delete env.CV_ADMIN_DIR
  delete env.CV_PANEL_URL
  if (url) env.CV_PANEL_URL = url
  child = spawn('target/release/craftverse-server', ['--serve'], {
    env,
    stdio: ['pipe', 'pipe', 'inherit'],
  })
  child.stdin.end(data)
  return panelClient(child, first)
}
const listen = async (server) => {
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  return server.address().port
}
try {
  const { api, origin, initial, request, events } = await start()
  assert.equal((await events()).status, 401)
  assert.equal((await request('status')).status, 401)
  assert.equal(
    (
      await request(
        'session',
        {},
        { Origin: 'https://evil.invalid', 'X-Forwarded-Host': 'evil.invalid' },
      )
    ).status,
    403,
  )
  assert.equal((await request('login', { password: 'not a real password' })).status, 401)
  assert.equal((await api('login', { password: initial })).state, 'change')
  assert.equal((await events()).status, 403)
  for (const action of [
    'save',
    'token',
    'profile',
    'status',
    'chat',
    'member',
    'restart',
    'export',
  ])
    assert.equal((await request(action)).status, 403)
  for (const value of ['short', initial])
    assert.equal((await request('password', { password: value })).status, 400)
  browser = await chromium.launch()
  const desktop = await browser.newContext({
    locale: 'zh-CN',
    viewport: { width: 1366, height: 900 },
  })
  const page = await desktop.newPage()
  const errors = []
  const streams = []
  let polls = 0
  page.on('response', (response) => {
    if (response.url() === origin + '/api/events') streams.push(response)
  })
  page.on('request', (request) => {
    if (request.url() === origin + '/api/status') polls++
  })
  page.on('pageerror', (e) => errors.push(e.message))
  await page.goto(origin)
  const capture = async (name) => {
    if (process.env.CV_CAPTURE) await page.screenshot({ path: 'dist/admin/' + name + '.png' })
  }
  await page.getByLabel('服务器密码').waitFor()
  await capture('login')
  await page.getByLabel('服务器密码').fill(initial)
  await page.getByRole('button', { name: '登录', exact: true }).click()
  await page.getByLabel('新密码', { exact: true }).fill(password)
  await page.getByLabel('确认新密码').fill(password)
  await page.getByRole('button', { name: '保存并进入面板' }).click()
  await expect(page.getByText('在线成员', { exact: true })).toBeVisible()
  assert.equal((await request('status')).status, 401)
  assert.equal((await request('login', { password: initial })).status, 401)
  await api('login', { password })
  assert.equal(
    (await events({ Origin: 'https://evil.invalid', 'Sec-Fetch-Site': 'same-origin' })).status,
    403,
  )
  assert.equal(streams.length, 1)
  assert.equal(streams[0].headers()['content-type'], 'text/event-stream')
  assert.equal(streams[0].headers()['x-accel-buffering'], 'no')
  await expect(page.locator('svg[width="110"]')).toBeVisible()
  const observer = await page.context().newPage()
  await observer.goto(origin)
  await expect(observer.getByText('在线成员', { exact: true })).toBeVisible()
  if (process.env.CV_CAPTURE) await page.getByText('密码已更改').waitFor({ state: 'hidden' })
  await capture('overview')
  const status = await api('status')
  assert.equal(status.online, 0)
  assert.deepEqual(status.members, [])
  assert.ok(status.resources.length > 0)
  const resource = status.resources[0].id
  await api('resource', { id: resource, enabled: true })
  await api('save')
  await api('restart')
  assert.equal((await api('status')).resources[0].enabled, true)
  assert.equal((await request('profile', { id: 'missing' })).status, 400)
  assert.equal((await api('status')).world, status.world)
  await api('profile', { id: 'coast' })
  assert.equal((await api('status')).world, 'coast:world:inlet')
  await expect(observer.locator('.world h2')).toHaveText('coast:world:inlet')
  await api('profile', { id: 'default' })
  await expect(observer.locator('.world h2')).toHaveText(status.world)
  await observer.close()
  await api('command', { text: '/say <em>hello</em>' })
  assert.equal((await api('command', { text: '/list' })).online, 0)
  assert.equal((await request('command', { text: '/shell whoami' })).status, 400)
  const file = await api('export')
  assert.ok(file.includes('CVWORLD/1') && !file.includes('PRIVATE KEY') && !file.includes(password))
  await page.getByText('聊天与命令', { exact: true }).first().click()
  await expect(page.getByRole('log')).toContainText('<em>hello</em>', { timeout: 7000 })
  await expect(page.locator('.stream em')).toHaveCount(0)
  await capture('chat')
  assert.deepEqual(errors, [])
  const rpc = async (token, method, params = {}, id = 3) =>
    fetch(origin + '/mcp', {
      method: 'POST',
      headers: {
        'Content-Type': 'application/json',
        Accept: 'application/json, text/event-stream',
        Authorization: 'Bearer ' + token,
        'MCP-Protocol-Version': '2025-11-25',
      },
      body: JSON.stringify({ jsonrpc: '2.0', method, params, ...(id ? { id } : {}) }),
    })
  const token = (await api('token', { enabled: true })).token
  assert.equal((await rpc('invalid', 'initialize')).status, 401)
  const hello = await (
    await rpc(token, 'initialize', {
      protocolVersion: '2025-11-25',
      capabilities: {},
      clientInfo: { name: 'test', version: '1' },
    })
  ).json()
  assert.equal(hello.result.protocolVersion, '2025-11-25')
  assert.equal((await rpc(token, 'notifications/initialized', {}, null)).status, 202)
  const tools = (await (await rpc(token, 'tools/list')).json()).result.tools
  assert.equal(tools.length, 9)
  assert.equal(
    tools.some((tool) => tool.name === 'token'),
    false,
  )
  const call = async (name, args = {}) =>
    await (await rpc(token, 'tools/call', { name, arguments: args })).json()
  assert.equal((await call('token')).error.code, -32602)
  assert.equal((await call('chat', { text: 'Hello from agent' })).result.isError, false)
  await expect(page.getByRole('log')).toContainText('Hello from agent', { timeout: 2000 })
  assert.equal((await api('status')).chat.at(-1).text, 'Hello from agent')
  assert.equal(polls, 0)
  assert.equal(streams.length, 1)
  assert.equal((await call('export')).result.content[0].type, 'resource')
  assert.equal((await call('restart')).result.isError, false)
  // Simulate an unwritable journal, without changing access to credentials.
  const journal = join(tmp, '.cv-admin', 'audit.json')
  renameSync(journal, journal + '.prev')
  mkdirSync(journal)
  const rotated = (await api('token', { enabled: true })).token
  assert.equal((await api('status')).auditPending, true)
  assert.equal((await rpc(rotated, 'ping')).status, 200)
  rmdirSync(journal)
  renameSync(journal + '.prev', journal)
  assert.equal((await rpc(token, 'ping')).status, 401)
  await api('token', { enabled: false })
  assert.equal((await api('status')).auditPending, false)
  assert.equal((await rpc(rotated, 'ping')).status, 401)
  const secret = join(tmp, '.cv-admin', 'admin.asc')
  const privateKey = readFileSync(secret, 'utf8')
  assert.ok(privateKey.includes('PGP PRIVATE KEY'))
  assert.ok(!JSON.stringify(await api('status')).includes('PGP'))
  assert.ok(!readFileSync(join(tmp, '.cv-admin', 'auth.json'), 'utf8').includes(password))
  if (spawnSync('gpg', ['--version']).status === 0) {
    // Independent interoperability check, in an isolated keyring with only the public key.
    const home = mkdtempSync(join(tmp, 'gpg-'))
    const gpg = (...args) =>
      execFileSync('gpg', ['--homedir', home, '--batch', '--no-options', ...args], {
        stdio: 'ignore',
      })
    const { events, signature } = JSON.parse(readFileSync(journal, 'utf8'))
    const signed = events.map(({ at, source, action, target }) => ({ at, source, action, target }))
    writeFileSync(join(home, 'data.json'), JSON.stringify(signed))
    writeFileSync(join(home, 'signature.asc'), signature)
    gpg('--import', join(tmp, '.cv-admin', 'admin.pub.asc'))
    gpg('--verify', join(home, 'signature.asc'), join(home, 'data.json'))
    console.log('GnuPG verified the signed audit journal')
  }
  console.log(
    'Password rotation, forced isolation, packages, export, restart, notice and MCP lifecycle passed',
  )
  await page
    .context()
    .request.post(origin + '/api/logout', { headers: { Origin: origin }, data: {} })
  await expect(page.getByLabel('服务器密码')).toBeVisible()
  await expect(page.getByRole('log')).toHaveCount(0)
  await page.close()
  const reopened = await start(false)
  await reopened.api('login', { password })
  assert.ok(privateKey === readFileSync(secret, 'utf8'))
  assert.ok((await reopened.api('status')).audit.some((e) => e.source === 'mcp'))
  await reopened.api('logout')
  assert.equal((await reopened.request('status')).status, 401)
  console.log('Clean process restart, signed audit and hidden OpenPGP identity passed')
  // Reverse proxy keeps the public Host, Origin and path intact, terminating TLS locally.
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
  const probe = reserve()
  const port = await listen(probe)
  await new Promise((resolve) => probe.close(resolve))
  let connection
  proxy = createServer(
    { key: readFileSync(join(tmp, 'key.pem')), cert: readFileSync(join(tmp, 'cert.pem')) },
    (req, res) => {
      const call = upstream(
        { method: req.method, host: '127.0.0.1', port, path: req.url, headers: req.headers },
        (reply) => {
          res.writeHead(reply.statusCode, reply.headers)
          if (req.url.endsWith('/api/events')) {
            connection = res
            res.on('close', () => reply.destroy())
          }
          reply.pipe(res)
        },
      )
      call.on('error', () => {
        res.writeHead(502).end()
      })
      req.pipe(call)
    },
  )
  const external = 'https://127.0.0.1:' + (await listen(proxy)) + '/ops/cv/'
  await start(false, external, port)
  const mobile = await browser.newPage({
    ignoreHTTPSErrors: true,
    locale: 'en-US',
    viewport: { width: 390, height: 844 },
  })
  await mobile.goto(external.slice(0, -1))
  await expect(mobile).toHaveURL(external)
  await mobile.locator('input[type=password]').fill(password)
  await mobile.getByRole('button', { name: 'Sign in', exact: true }).click()
  await expect(mobile.getByRole('heading', { name: 'Overview' })).toBeVisible()
  const cookies = await mobile.context().cookies()
  assert.ok(cookies.some((c) => c.path === '/ops/cv/api/' && c.httpOnly && c.secure))
  assert.ok(
    await mobile.evaluate(
      () => globalThis.document.documentElement.scrollWidth <= globalThis.innerWidth,
    ),
  )
  if (process.env.CV_CAPTURE) await mobile.screenshot({ path: 'dist/admin/mobile.png' })
  const remote = mobile.context().request
  const old = connection
  old.destroy()
  await expect(mobile.getByText('Connection lost', { exact: true })).toBeVisible()
  await expect(mobile.getByText('Server online', { exact: true })).toBeVisible({ timeout: 12000 })
  assert.notEqual(connection, old)
  const proxied = await remote.post(external + 'api/token', {
    headers: { Origin: new URL(external).origin },
    data: { enabled: true },
  })
  assert.equal(proxied.status(), 200)
  const bearer = (await proxied.json()).token
  const agent = () =>
    remote.post(external + 'mcp', {
      headers: { Authorization: 'Bearer ' + bearer, Accept: 'application/json, text/event-stream' },
      data: { jsonrpc: '2.0', id: 1, method: 'tools/list' },
    })
  assert.equal((await (await agent()).json()).result.tools.length, 9)
  const changed = await remote.post(external + 'api/password', {
    headers: { Origin: new URL(external).origin },
    data: { current: password, password: randomBytes(32).toString('hex') },
  })
  assert.equal(changed.status(), 200)
  await expect(mobile.getByLabel('Server password', { exact: true })).toBeVisible()
  console.log('SSE initial snapshot, metrics, multi-tab updates, reconnect and invalidation passed')
  assert.equal((await agent()).status(), 401)
  const fallback = await browser.newPage({ ignoreHTTPSErrors: true, locale: 'fr-FR' })
  await fallback.goto(external)
  await fallback.getByLabel('服务器密码').waitFor()
  console.log(
    'HTTPS reverse proxy, nested base, redirect, mobile, Secure cookie, MCP revocation and locale fallback passed',
  )
} finally {
  await stop()
  if (proxy) {
    proxy.close()
    proxy.closeAllConnections()
  }
  await browser?.close()
  rmSync(tmp, { recursive: true, force: true })
}
