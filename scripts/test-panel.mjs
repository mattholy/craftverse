import { strict as assert } from 'node:assert'
import { spawn, spawnSync, execFileSync } from 'node:child_process'
import { createHash, randomBytes } from 'node:crypto'
import {
  globSync,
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
import { unpack } from '../shared/cvpack/archive.ts'
import { filesFor, packBytes, release } from './panel-fixtures.mjs'
import { serverLibrary } from './server-library.mjs'
import './check-cvpack.mjs'
import './panel-packages.mjs'
import { panelClient } from './panel-test-client.mjs'

const tmp = mkdtempSync(join(tmpdir(), 'cv-panel-'))
const data = serverLibrary(undefined, 'tests/fixtures/games.json')
const password = randomBytes(4).toString('hex')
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
  assert.equal((await request('githubPackage')).status, 401)
  assert.equal((await request('githubVersions')).status, 401)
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
    'create',
    'edit',
    'install',
    'githubPackage',
    'githubVersions',
    'import',
    'start',
    'stop',
    'delete',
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
  for (const value of ['1234567', initial])
    assert.equal((await request('password', { password: value })).status, 400)
  browser = await chromium.launch()
  const desktop = await browser.newContext({
    locale: 'zh-CN',
    viewport: { width: 1366, height: 900 },
  })
  const page = await desktop.newPage()
  const errors = []
  const streams = []
  const installs = []
  let polls = 0
  let detailRequests = 0
  page.on('response', (response) => {
    if (response.url() === origin + '/api/events') streams.push(response)
  })
  page.on('request', (request) => {
    if (request.url() === origin + '/api/status') polls++
    if (request.url() === origin + '/api/packageDetails') detailRequests++
    if (request.url() === origin + '/api/install') installs.push(request.postDataJSON().github)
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
  const idle = await api('status')
  assert.equal(idle.active, null)
  assert.deepEqual(idle.worlds, [])
  assert.deepEqual(idle.shaders, [])
  assert.equal((await request('save')).status, 400)
  assert.equal((await request('start', { id: '../.cv-admin' })).status, 400)
  const click = (name) => page.getByRole('button', { name, exact: true }).click()
  const publicLabels = () =>
    expect(page.locator('body')).not.toContainText(
      /玩法配置|玩法包|\bdefault\b|[a-z0-9_-]+:world:/,
      {
        useInnerText: true,
      },
    )
  await expect(page.locator('.world h2')).toHaveText('等待启动世界')
  await click('世界管理')
  await click('创建世界')
  await page.getByLabel('世界名称', { exact: true }).fill('山林')
  await publicLabels()
  const basic = page.getByRole('tab', { name: '基础设置', exact: true })
  const mods = page.getByRole('tab', { name: '模组设置', exact: true })
  const resources = page.getByRole('tab', { name: '资源包设置', exact: true })
  const stack = page.getByTestId('transfer-resources').getByTestId('pack-active')
  const shaders = page.getByTestId('transfer-shaders')
  const worldTabs = ['基础设置', '模组设置', '资源包设置']
  await expect(page.getByRole('tab')).toHaveText(worldTabs)
  await expect(basic).toHaveAttribute('aria-selected', 'true')
  await basic.press('ArrowRight')
  await expect(mods).toBeFocused()
  await expect(page.getByTestId('transfer-mods')).toBeVisible()
  await mods.press('End')
  await expect(resources).toBeFocused()
  await expect(shaders).toContainText('光影包')
  const pinned = async (list) => {
    const base = list.locator('li').last()
    await expect(base).toHaveAttribute('data-testid', 'pack-default')
    await expect(base).toContainText('默认材质包')
    await expect(base.locator('button, [role="switch"]')).toHaveCount(0)
  }
  await pinned(stack)
  await resources.press('Home')
  await expect(basic).toBeFocused()
  await expect(page.getByLabel('世界名称', { exact: true })).toHaveValue('山林')
  await page.getByLabel('世界种子', { exact: true }).fill('18446744073709551615')
  await click('创建')
  await expect(page.locator('.slot h2')).toHaveText('山林')
  const created = await api('status')
  assert.equal(created.active, null)
  const home = created.worlds[0]
  assert.equal(home.number, 1)
  assert.equal(home.seed, '18446744073709551615')
  assert.deepEqual(home.resources, [])
  assert.deepEqual(home.shaders, [])
  await click('启动')
  await expect(page.locator('.slot.live h2')).toHaveText('山林')
  await publicLabels()
  await expect(page.getByRole('button', { name: '删除', exact: true })).toBeDisabled()
  assert.equal((await request('delete', { id: home.id })).status, 400)
  await page.locator('nav').getByText('服务器概览', { exact: true }).click()
  await expect(page.locator('svg[width="110"]')).toBeVisible()
  await publicLabels()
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
  const coast = await api('create', { name: '海岸', seed: '42', profile: 'coast' })
  await api('start', { id: coast.id })
  assert.equal((await request('chat', { expectedWorld: home.id, text: 'stale' })).status, 400)
  assert.deepEqual((await api('status')).chat, [])
  assert.equal((await api('status')).world, 'coast:world:inlet')
  await expect(observer.locator('.world h2')).toHaveText('海岸')
  await api('chat', { text: 'Coast only' })
  await api('start', { id: home.id })
  assert.deepEqual((await api('status')).chat, [])
  await expect(observer.locator('.world h2')).toHaveText(home.name)
  await observer.close()
  await api('command', { text: '/say <em>hello</em>' })
  assert.equal((await api('command', { text: '/list' })).online, 0)
  assert.equal((await request('command', { text: '/shell whoami' })).status, 400)
  const file = await api('export')
  assert.ok(file.includes('CVWORLD/1') && !file.includes('PRIVATE KEY') && !file.includes(password))
  const bundle = { name: '移入', profile: 'default', file: file.toString('base64') }
  assert.equal(
    (await request('import', { ...bundle, file: file.subarray(0, -1).toString('base64') })).status,
    400,
  )
  assert.equal((await request('import', { ...bundle, profile: 'coast' })).status, 400)
  assert.equal((await api('status')).worlds.length, 2)
  await page.locator('nav').getByText('世界管理', { exact: true }).click()
  await click('导入世界')
  await page
    .locator('input[accept=".cvworld"]')
    .setInputFiles({ name: 'test.cvworld', mimeType: 'application/octet-stream', buffer: file })
  await expect(page.getByLabel('世界名称', { exact: true })).toHaveValue(home.name)
  await resources.click()
  await expect(shaders).toContainText('光影包')
  await basic.click()
  await publicLabels()
  await page.getByLabel('世界名称', { exact: true }).fill(bundle.name)
  await click('导入')
  await expect(page.locator('.slot h2')).toHaveCount(3)
  const copy = (await api('status')).worlds.find((w) => w.name === bundle.name)
  assert.notEqual(copy.id, home.id)
  assert.equal(copy.seed, home.seed)
  assert.ok((await api('export', { id: copy.id })).includes('CVWORLD/1'))
  assert.equal((await api('status')).active, home.id)
  await page.locator('nav').getByText('模组与资源包', { exact: true }).click()
  await expect(page.getByRole('button', { name: '本地安装' })).toBeVisible()
  await publicLabels()
  await click('本地安装')
  await expect(page.getByText(/服务器不会分发本地安装包/)).toBeVisible()
  const picker = page.locator('input[accept=".cvpack"]')
  const upload = (name, files) =>
    picker.setInputFiles({ name, mimeType: 'application/octet-stream', buffer: packBytes(files) })
  await expect(
    page.locator('input[webkitdirectory], input[accept=".json"], input[multiple]'),
  ).toHaveCount(0)
  await picker.setInputFiles({
    name: 'bare.json',
    mimeType: 'application/json',
    buffer: Buffer.from('{}'),
  })
  await expect(page.getByRole('button', { name: '安装', exact: true })).toBeDisabled()
  const cwd = 'tests/fixtures/packs/bay'
  const bayFiles = Object.fromEntries(
    globSync('**/*.json', { cwd }).map((path) => [path, readFileSync(join(cwd, path), 'utf8')]),
  )
  const rejected = await request('install', { files: bayFiles })
  assert.equal(rejected.status, 400)
  assert.equal((await rejected.json()).error, 'packageInvalid')
  delete bayFiles['manifest.json']
  const tides = filesFor(
    'tides',
    {
      type: ['mod'],
      dependencies: { craftverse: '*' },
      permission: ['open'],
      default_locale: 'en-US',
      name: { 'zh-CN': '滨海工坊', 'en-US': 'Coastal workshop' },
      short_desc: { zh: '制作潮池工具', 'en-US': 'Build rock pool tools' },
      long_desc: { 'zh-CN': 'docs/zh-CN.md', 'en-US': 'README.md' },
    },
    {
      ...Object.fromEntries(
        Object.entries(bayFiles).map(([k, v]) => [k, v.replaceAll('bay:', 'tides:')]),
      ),
      'docs/zh-CN.md': '# 潮池\n**港口**工坊',
    },
  )
  const manifest = JSON.parse(tides['manifest.cv.json'])
  const withManifest = (patch) => ({
    ...tides,
    'manifest.cv.json': JSON.stringify({ ...manifest, ...patch }),
  })
  for (const patch of [
    { default_locale: undefined },
    { default_locale: 'en_US' },
    { name: { 'zh-CN': '滨海工坊', en: 'Coastal workshop' } },
    { short_desc: { zh: '制作潮池工具' } },
    { long_desc: { 'zh-CN': 'docs/zh-CN.md', en: 'README.md' } },
    { long_desc: { ...manifest.long_desc, fr: 'missing.md' } },
  ]) {
    const response = await request('install', { files: withManifest(patch) })
    assert.equal(response.status, 400)
    assert.equal((await response.json()).error, 'packageInvalid')
  }
  await upload('invalid.cvpack', withManifest({ short_desc: { zh: '缺少默认语言' } }))
  await click('安装')
  await expect(page.getByText(/安装包无效/)).toBeVisible()
  assert.deepEqual(installs, [])
  assert.deepEqual(await api('packageDetails'), [])
  await upload('bay.cvpack', tides)
  await click('安装')
  await expect.poll(async () => (await api('status')).mods.map((m) => m.id)).toContain('tides')
  const find = page.getByLabel('搜索名称、作者或简介')
  await find.fill('Estuary')
  await expect(page.locator('.pack img')).toHaveCount(1)
  const details = (await api('packageDetails')).find((p) => p.id === 'tides')
  assert.equal(details.info.default_locale, manifest.default_locale)
  assert.deepEqual(details.info.name, manifest.name)
  assert.deepEqual(details.info.short_desc, manifest.short_desc)
  assert.deepEqual(details.info.description, {
    'zh-CN': tides['docs/zh-CN.md'],
    'en-US': tides['README.md'],
  })
  const detailsBefore = detailRequests
  const digest = (await api('status')).mods.find((m) => m.id === 'tides').digest
  const selected = page.locator('[data-value="tides@1.0.0"] .pack')
  await find.fill('滨海工坊')
  await expect(selected.locator('.summary')).toHaveText('制作潮池工具')
  await find.fill('潮池工具')
  await expect(page.locator('.details h2')).toHaveText('滨海工坊')
  await expect(page.locator('.description strong')).toHaveText('港口')
  await find.fill('tides')
  await click('选择语言')
  await page.getByText('English', { exact: true }).click()
  await expect(selected.locator('strong')).toHaveText('Coastal workshop')
  await expect(selected.locator('.summary')).toHaveText('Build rock pool tools')
  await expect(page.locator('.details h2')).toHaveText('Coastal workshop')
  await expect(page.locator('.description strong')).toHaveText('Harbor')
  await expect(page.locator('.details code')).toHaveText(digest)
  const findEnglish = page.getByLabel('Search names, authors or descriptions')
  await findEnglish.fill('滨海工坊')
  await expect(selected).toHaveCount(0)
  await findEnglish.fill('rock pool')
  await expect(selected).toBeVisible()
  await click('Choose language')
  await page.getByText('简体中文', { exact: true }).click()
  await expect(selected).toHaveCount(0)
  await find.fill('tides')
  await expect(page.locator('.description strong')).toHaveText('港口')
  await expect(page.locator('.details code')).toHaveText(digest)
  assert.equal(detailRequests, detailsBefore)
  assert.deepEqual(
    (await api('packageDetails')).find((p) => p.id === 'tides'),
    details,
  )
  const downloaded = page.waitForEvent('download')
  await click('导出包')
  const savedFiles = await unpack(readFileSync(await (await downloaded).path()))
  assert.deepEqual(savedFiles, tides)
  await find.fill('')
  const paint = {
    id: 'isle:resource:dawn',
    version: '1.0.0',
    colors: { 'craftverse:block:stone': [44, 88, 123] },
  }
  const paintFiles = filesFor(
    'isle',
    {
      type: ['resource'],
      resources: ['textures'],
      default_locale: 'en-US',
      name: { 'en-US': 'Sunrise palette' },
      short_desc: { 'en-US': 'Color the coast' },
      long_desc: { 'en-US': 'README.md' },
    },
    {
      'resources/resource.json': JSON.stringify(paint),
    },
  )
  const palette = packBytes(paintFiles)
  const githubRoute = origin + '/api/githubPackage'
  const githubRequests = []
  page.on('request', (req) => {
    if (new URL(req.url()).hostname.includes('github')) githubRequests.push(req.url())
  })
  for (const github of ['http://localhost/a/b', 'https://github.com/demo/colors?token=private']) {
    const invalid = await request('githubPackage', { github })
    assert.equal(invalid.status, 400)
    assert.equal((await invalid.json()).error, 'github')
  }
  await click('本地安装')
  await picker.setInputFiles({ name: 'dawn.zip', mimeType: 'application/zip', buffer: palette })
  await expect(page.getByRole('button', { name: '安装', exact: true })).toBeDisabled()
  await click('取消')
  await click('GitHub 安装')
  const repository = 'https://github.com/demo/colors'
  const source = repository + '/releases/tag/v1.0.0'
  const input = page.getByLabel('GitHub 地址', { exact: true })
  await input.fill(repository + '/blob/dist/isle-1.0.0.zip')
  await expect(page.getByRole('button', { name: '安装', exact: true })).toBeDisabled()
  await expect(page.getByText(/无法从 GitHub 读取包/)).toBeVisible()
  await input.fill(source.replace('github.com', 'user:pass@github.com'))
  await expect(page.getByRole('button', { name: '安装', exact: true })).toBeDisabled()
  await expect(page.getByText(/无法从 GitHub 读取包/)).toBeVisible()
  assert.deepEqual(installs, [undefined])
  if (process.env.CV_PANEL_GITHUB_LIVE === '1') {
    // The published UI mod exercises the real network path but must never
    // become a server mod. Check the exact bytes before verifying rejection.
    const repo = 'https://github.com/mattholy/craftverse-mod-backpack'
    const tag = repo + '/releases/tag/v1.0.3'
    const current = await request('githubPackage', { github: tag, current: '1.0.3' })
    assert.equal(current.status, 204)
    for (const github of [tag, repo, repo + '/releases/latest']) {
      await input.fill(github)
      const pending = page.waitForResponse(githubRoute, { timeout: 100000 })
      await click('安装')
      const response = await pending
      if (!response.ok()) assert.fail('GitHub download failed: ' + (await response.json()).error)
      await expect(page.getByText(/独立服暂不支持界面模组/)).toBeVisible()
      assert.match(response.headers()['content-disposition'], /backpack-.*\.cvpack$/)
      const bytes = await response.body()
      const digest = createHash('sha256').update(bytes).digest('hex')
      if (github === tag)
        assert.equal(digest, '301e14528b6556127bd28a600427381d62ec7f21949189549a6e951683672987')
      const manifest = JSON.parse((await unpack(bytes))['manifest.cv.json'])
      assert.equal(manifest.id, 'backpack')
      assert.deepEqual(response.request().postDataJSON(), {
        github: repo + '/releases/tag/v' + manifest.version.join('.'),
      })
      assert.deepEqual(installs, [undefined])
      console.log('Live server GitHub download', github, bytes.length, digest)
    }
    assert.deepEqual(githubRequests, [])
  }
  // Ordinary CI has no GitHub dependency. Only stub the download response,
  // keeping the panel importer and server's installation transaction real.
  const downloads = []
  await page.route(
    githubRoute,
    (route) =>
      route.fulfill({
        body: palette,
        headers: { 'Content-Disposition': "attachment; filename*=UTF-8''dawn.zip" },
      }),
    { times: 1 },
  )
  await page.route(origin + '/api/githubVersions', (route) => {
    assert.deepEqual(route.request().postDataJSON(), { github: repository })
    return route.fulfill({ json: ['1.1.0', '1.0.0'] })
  })
  await input.fill(repository + '?token=private#local')
  const selectRelease = async () => {
    await page.locator('.n-modal .n-select').filter({ hasText: 'v1.1.0' }).click()
    await page.locator('.n-base-select-option').filter({ hasText: 'v1.0.0' }).click()
  }
  await selectRelease()
  await click('安装')
  await expect(page.getByText(/安装包无效/)).toBeVisible()
  assert.deepEqual(installs, [undefined])
  await page.route(githubRoute, (route) => {
    downloads.push(route.request().postDataJSON())
    return route.fulfill({
      body: palette,
      headers: { 'Content-Disposition': "attachment; filename*=UTF-8''isle-1.0.0.cvpack" },
      contentType: 'application/octet-stream',
    })
  })
  await click('安装')
  await expect
    .poll(async () => (await api('status')).resources.map((m) => m.id))
    .toContain(paint.id)
  assert.deepEqual(installs, [undefined, source])
  assert.deepEqual(downloads, [{ github: source }])
  await page.unroute(githubRoute)
  const shaderFiles = (id, patch = 0) =>
    filesFor(
      id,
      {
        type: ['resource'],
        resources: ['shader'],
        version: [1, 0, patch],
        repo: 'https://github.com/demo/' + id,
      },
      {
        'resources/effects.json': JSON.stringify({
          passes: [{ op: 'bloom', input: 'color', output: 'glow' }],
        }),
      },
    )
  await click('本地安装')
  await upload('glow.cvpack', shaderFiles('glow'))
  await click('安装')
  await expect
    .poll(async () => (await api('status')).shaders)
    .toEqual([{ id: 'glow', version: '1.0.0' }])
  assert.deepEqual(installs, [undefined, source, undefined])
  await api('install', { files: shaderFiles('haze') })
  await expect(page.locator('[data-name=shaders]')).toHaveCount(0)
  await page.locator('[data-name=resources]').click()
  await find.fill('Sunrise palette')
  await expect(page.locator('.details h2')).toHaveText('Sunrise palette')
  await expect(page.locator('.pack .summary')).toHaveText('Color the coast')
  await expect(page.locator('.description strong')).toHaveText('Harbor')
  await find.fill('')
  console.log('Localized names, search, Markdown, fallback and unchanged package locks passed')
  await expect(page.getByTestId('shaders-available')).toContainText('glow')
  await expect(page.getByTestId('shaders-available')).toContainText('haze')
  await api('install', { files: shaderFiles('smoke') })
  const replacement = packBytes(shaderFiles('smoke', 1))
  await page.route(githubRoute, (route) => {
    downloads.push(route.request().postDataJSON())
    return route.fulfill({
      body: replacement,
      headers: { 'Content-Disposition': "attachment; filename*=UTF-8''smoke-1.0.1.cvpack" },
      contentType: 'application/octet-stream',
    })
  })
  const smoke = page.locator('[data-value="smoke@1.0.0"] .pack')
  await smoke.click()
  await click('检查更新')
  await expect(smoke.locator('.art i')).toBeVisible()
  const submit = async (name) => {
    await click(name)
    await page.locator('.n-dialog').getByRole('button', { name, exact: true }).click()
  }
  await submit('更新包')
  const updatedSmoke = page.locator('[data-value="smoke@1.0.1"] .pack')
  await expect(updatedSmoke).toContainText('1.0.1')
  const latest = { current: '1.0.0', github: 'https://github.com/demo/smoke/releases/latest' }
  assert.deepEqual(downloads, [{ github: source }, latest, latest])
  assert.deepEqual(githubRequests, [])
  await page.unroute(githubRoute)
  await expect(smoke).toContainText('1.0.0')
  await expect(smoke.locator('.art i')).toHaveCount(0)
  await submit('删除包')
  await expect(smoke).toHaveCount(0)
  await updatedSmoke.click()
  await submit('删除包')
  await expect(updatedSmoke).toHaveCount(0)
  assert.equal(
    (await api('packageDetails')).some((p) => p.id === 'smoke'),
    false,
  )
  const addon = await api('create', {
    name: '海湾',
    seed: '42',
    profile: 'default',
    resources: [paint.id],
  })
  const editSlot = async (name) => {
    const card = page
      .locator('.slot')
      .filter({ has: page.getByRole('heading', { name, exact: true }) })
    await card.getByRole('button', { name: '编辑', exact: true }).click()
    await expect(page.getByRole('tab')).toHaveText(worldTabs)
    await expect(page.getByLabel('世界名称', { exact: true })).toHaveValue(name)
    await expect(page.getByLabel('世界种子', { exact: true })).toHaveCount(0)
    await expect(page.getByRole('radio')).toHaveCount(0)
    await publicLabels()
  }
  const pack = (side, value) =>
    page.getByTestId('pack-' + side).locator(`li[data-value="${value}"]`)
  const toggle = (side, value) => pack(side, value).getByRole('button').first().click()
  const slot = (state, id) => state.worlds.find((world) => world.id === id)
  const paintKey = paint.id + '@1.0.0'
  for (const files of [tides, paintFiles, shaderFiles('glow')])
    await api('install', { files: release(files, [1, 0, 1]) })
  await page.locator('nav').getByText('世界管理', { exact: true }).click()
  const selectVersion = async (version, before) => {
    for (const [kind, id] of [
      ['mods', 'tides'],
      ['resources', paint.id],
      ['shaders', 'glow'],
    ]) {
      if (kind !== 'shaders') await (kind === 'mods' ? mods : resources).click()
      if (before) await expect(pack('active', id + '@' + before)).toBeVisible()
      await toggle('available', id + '@' + version)
      await expect(pack('active', id + '@' + version)).toBeVisible()
      if (id === 'tides') await expect(pack('active', id + '@' + version)).toContainText('滨海工坊')
      const transfer = page.getByTestId('transfer-' + kind)
      await expect(transfer.getByTestId('pack-active').locator('[data-value]')).toHaveCount(1)
      assert.ok(await transfer.evaluate((el) => el.scrollWidth <= el.clientWidth))
    }
    await basic.click()
    await expect(page.getByTestId('pack-summary').locator('span')).toHaveCount(3)
    await expect(page.getByTestId('pack-summary')).toContainText('滨海工坊')
  }
  const beforeCreate = await api('status')
  await click('创建世界')
  await page.getByLabel('世界名称', { exact: true }).fill('临时')
  await selectVersion('1.0.1')
  await click('取消')
  await expect(mods).toHaveCount(0)
  const cancelled = await api('status')
  assert.deepEqual(cancelled.worlds, beforeCreate.worlds)
  assert.deepEqual(cancelled.lifecycle, beforeCreate.lifecycle)
  await click('创建世界')
  await expect(page.getByTestId('pack-summary')).toHaveCount(0)
  await page.getByLabel('世界名称', { exact: true }).fill('生存')
  await page.getByLabel('世界种子', { exact: true }).fill('29')
  await page.locator('.n-radio__label').filter({ hasText: '生存' }).click()
  await expect(page.getByRole('radio', { name: '生存' })).toBeChecked()
  await selectVersion('1.0.0')
  assert.deepEqual((await api('status')).worlds, beforeCreate.worlds)
  await click('创建')
  await expect(page.locator('.slot')).toHaveCount(5)
  const createdFifth = await api('status')
  const initialFifth = createdFifth.worlds.find((world) => world.name === '生存')
  assert.equal(initialFifth.mode, 'survival')
  const fifth = { id: initialFifth.id }
  const verifySelection = (state, version) => {
    const entry = slot(state, fifth.id)
    assert.deepEqual(entry.mods, ['tides@' + version])
    assert.deepEqual(entry.resources, [paint.id + '@' + version])
    assert.deepEqual(entry.shaders, ['glow@' + version])
  }
  const history = (state, event) =>
    state.lifecycle.filter((e) => e.world === fifth.id && e.event === event)
  verifySelection(createdFifth, '1.0.0')
  assert.deepEqual(
    history(createdFifth, 'on_init')
      .map((e) => e.id)
      .sort(),
    ['glow', 'isle', 'tides'],
  )
  await page.setViewportSize({ width: 375, height: 740 })
  await editSlot('生存')
  await selectVersion('1.0.1', '1.0.0')
  await resources.click()
  await expect(pack('active', 'glow@1.0.1')).toBeVisible()
  assert.ok(await page.getByRole('tablist').evaluate((el) => el.scrollWidth <= el.clientWidth))
  assert.deepEqual((await api('status')).lifecycle, createdFifth.lifecycle)
  await page.keyboard.press('Escape')
  await expect(mods).toHaveCount(0)
  await page.setViewportSize({ width: 1366, height: 900 })
  const afterCancel = await api('status')
  assert.deepEqual(afterCancel.worlds, createdFifth.worlds)
  assert.deepEqual(afterCancel.lifecycle, createdFifth.lifecycle)
  await editSlot('生存')
  await selectVersion('1.0.1', '1.0.0')
  await click('保存更改')
  await expect(mods).toHaveCount(0)
  const switched = await api('status')
  verifySelection(switched, '1.0.1')
  const changes = history(switched, 'on_update')
  assert.deepEqual(changes.map((e) => e.id).sort(), ['glow', 'isle', 'tides'])
  assert.ok(changes.every((e) => e.previous === '1.0.0' && e.version === '1.0.1'))
  assert.deepEqual(slot(switched, addon.id).resources, [paintKey])
  await editSlot('生存')
  await expect(page.getByTestId('pack-summary').locator('span')).toHaveText([
    /1\.0\.1/,
    /1\.0\.1/,
    /1\.0\.1/,
  ])
  await click('取消')
  await expect(mods).toHaveCount(0)
  console.log('Confirmed and cancelled versioned world drafts across mods, resources and shaders')
  assert.equal(
    (await request('create', { name: '第六', profile: 'default', seed: '20' })).status,
    400,
  )
  const referenced = (await api('packageDetails')).find(
    (pack) => pack.id === 'tides' && pack.version === '1.0.1',
  )
  const inUse = await request('uninstall', { id: referenced.id, revision: referenced.revision })
  assert.equal(inUse.status, 400)
  assert.equal((await inUse.json()).error, 'packageInUse')
  const full = await api('status')
  assert.equal(full.worlds.length, 5)
  const previous = slot(full, home.id)
  assert.deepEqual(previous.resources, [resource])
  const edit = {
    id: home.id,
    name: '秋林',
    profile: previous.profile,
    mods: [],
    resources: [paintKey],
    shaders: [],
  }
  assert.equal((await request('edit', edit)).status, 400)
  for (const patch of [
    { name: copy.name },
    { seed: '1' },
    { mode: 'survival' },
    { mods: ['tides@1.0.0'] },
    { resources: ['missing'] },
    { shaders: ['missing'] },
    { shaders: ['haze@1.0.0', 'glow@1.0.0'] },
  ])
    assert.equal((await request('edit', { ...edit, previous, ...patch })).status, 400)
  assert.deepEqual(slot(await api('status'), home.id), previous)
  await api('edit', { ...edit, previous })
  // A second admin still has the original dialog open. Do not overwrite the newer edit.
  assert.equal((await request('edit', { ...edit, previous, name: '过期' })).status, 400)
  const live = await api('status')
  assert.equal(live.active, home.id)
  assert.deepEqual(slot(live, home.id), { ...previous, ...edit })
  assert.deepEqual(
    live.resources.filter((r) => r.enabled).map((r) => r.id),
    [paint.id],
  )
  assert.deepEqual(live.chat, full.chat)

  await page.locator('nav').getByText('世界管理', { exact: true }).click()
  await expect(page.locator('.slot.live h2')).toHaveText(edit.name)
  await expect(page.getByRole('button', { name: '创建世界', exact: true })).toBeDisabled()
  await editSlot(edit.name)
  await mods.click()
  await expect(page.getByText('请先停止世界再调整模组。')).toBeVisible()
  await expect(pack('available', 'tides@1.0.0').getByRole('button')).toBeDisabled()
  await resources.click()
  await toggle('active', paintKey)
  await expect(pack('available', paintKey)).toBeVisible()
  await click('取消')
  await expect(mods).toHaveCount(0)
  assert.deepEqual(slot(await api('status'), home.id), { ...previous, ...edit })
  await editSlot(edit.name)
  await resources.click()
  await expect(pack('active', paintKey)).toBeVisible()
  await toggle('available', resource)
  await pinned(stack)
  await expect(stack.locator('li').first()).toHaveAttribute('data-value', resource)
  await expect(pack('active', resource).getByRole('button', { name: /^上移/ })).toBeDisabled()
  await pack('active', resource).getByRole('button', { name: /^下移/ }).press('Enter')
  await expect(pack('active', resource).getByRole('button').first()).toBeFocused()
  await expect(stack.locator('li').first()).toHaveAttribute('data-value', paintKey)
  await expect(pack('active', resource).getByRole('button', { name: /^下移/ })).toBeDisabled()
  await pack('active', resource).getByRole('button', { name: /^上移/ }).click()
  await expect(stack.locator('li').first()).toHaveAttribute('data-value', resource)
  await pinned(stack)
  await toggle('available', 'haze@1.0.0')
  await toggle('available', 'glow@1.0.0')
  await expect(shaders.getByTestId('pack-active').locator('li')).toHaveCount(1)
  await expect(pack('active', 'glow@1.0.0')).toBeVisible()
  await expect(pack('available', 'haze@1.0.0')).toBeVisible()
  await basic.click()
  await expect(page.getByTestId('pack-summary').locator('span')).toHaveCount(3)
  // Display order is highest priority first. The wire format applies overlays last.
  const renamed = {
    ...previous,
    name: '黎明林地',
    resources: [paintKey, resource],
    shaders: ['glow@1.0.0'],
  }
  await page.getByLabel('世界名称', { exact: true }).fill(renamed.name)
  await click('保存更改')
  await expect(page.locator('.slot.live h2')).toHaveText(renamed.name)
  await expect(resources).toHaveCount(0)
  await expect(page.locator('.slot.live .packs')).toContainText('光影包已激活（1）')
  assert.deepEqual(slot(await api('status'), home.id), renamed)
  await page.locator('nav').getByText('模组与资源包', { exact: true }).click()
  await page.locator('[data-name=resources]').click()
  const current = page.getByTestId('resources-active')
  await pinned(current)
  await expect(current.locator('li').first()).toHaveAttribute('data-value', resource)
  await expect(page.getByTestId('shaders-active')).toContainText('glow')
  await expect(page.locator('.browser [role="switch"]')).toHaveCount(0)
  await page.locator('[data-value="glow@1.0.0"] .pack').click()
  await expect(page.getByRole('button', { name: '删除包', exact: true })).toBeDisabled()
  await expect(page.locator('.details')).toContainText(renamed.name)
  await page.locator('[data-value="glow@1.0.1"] .pack').click()
  await expect(page.locator('.details')).toContainText('生存')
  await expect(page.locator('.details')).not.toContainText(renamed.name)
  assert.deepEqual(slot(await api('status'), home.id), renamed)
  await page.locator('nav').getByText('世界管理', { exact: true }).click()
  await editSlot(renamed.name)
  await resources.click()
  await expect(stack.locator('li').first()).toHaveAttribute('data-value', resource)
  await pack('active', paintKey).getByRole('button', { name: /^上移/ }).click()
  await toggle('active', 'glow@1.0.0')
  assert.deepEqual(slot(await api('status'), home.id), renamed)
  await click('取消')
  await expect(mods).toHaveCount(0)
  assert.deepEqual(slot(await api('status'), home.id), renamed)

  const bay = { ...slot(full, addon.id), name: '潮汐海湾', mods: ['tides@1.0.0'] }
  const originalBay = slot(full, addon.id)
  const incompatible = await request('edit', {
    id: addon.id,
    previous: originalBay,
    name: bay.name,
    profile: 'coast',
    mods: [],
    resources: [],
  })
  assert.equal(incompatible.status, 400)
  assert.equal((await incompatible.json()).error, 'modConflict')
  assert.deepEqual(slot(await api('status'), addon.id), originalBay)
  await editSlot(slot(full, addon.id).name)
  await mods.click()
  await toggle('available', 'tides@1.0.0')
  await expect(pack('active', 'tides@1.0.0')).toBeVisible()
  await basic.click()
  await expect(page.getByTestId('pack-summary')).toContainText('滨海工坊')
  await page.getByLabel('世界名称', { exact: true }).fill(bay.name)
  await click('保存更改')
  await expect(page.getByRole('heading', { name: bay.name, exact: true })).toBeVisible()
  const counts = page.locator('.slot').filter({ hasText: bay.name }).locator('.packs')
  await expect(counts).toContainText('模组已激活（1）')
  await expect(counts).toContainText('材质包已激活（1）')
  const edited = await api('status')
  assert.equal(edited.active, home.id)
  assert.deepEqual(slot(edited, addon.id), bay)
  assert.equal(edited.worlds.length, 5)
  console.log(
    'Live edits, stale and immutable field rejection, pack selection, ordering and cancellation passed',
  )
  await api('start', addon)
  assert.ok((await api('status')).resources.some((r) => r.enabled && r.id === paint.id))
  await api('stop', addon)
  assert.equal((await api('status')).active, null)
  await api('start', copy)
  assert.deepEqual((await api('status')).chat, [])
  await api('start', home)
  await api('delete', fifth)
  assert.deepEqual(
    history(await api('status'), 'on_uninstall')
      .map((e) => e.id)
      .sort(),
    ['glow', 'isle', 'tides'],
  )
  assert.equal((await request('start', fifth)).status, 400)
  const checkpoint = join(tmp, 'worlds', copy.id, 'world.json')
  renameSync(checkpoint, checkpoint + '.unavailable')
  assert.equal((await request('start', copy)).status, 400)
  assert.equal((await api('status')).active, home.id)
  renameSync(checkpoint + '.unavailable', checkpoint)
  console.log(
    'Idle start, 5 slots, archive round trip, failed switch, local mod and mocked GitHub palette passed',
  )
  await page.getByText('聊天与命令', { exact: true }).first().click()
  await expect(page.getByRole('log')).toContainText('<em>hello</em>', { timeout: 7000 })
  await expect(page.locator('.stream em')).toHaveCount(0)
  await expect(page.getByRole('log')).toContainText('已启动世界')
  await expect(page.getByRole('log')).toContainText('无法读取世界检查点')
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
  const persisted = await reopened.api('status')
  assert.deepEqual(persisted.worlds[0], renamed)
  assert.deepEqual(persisted.shaders.map((pack) => pack.id + '@' + pack.version).sort(), [
    'glow@1.0.0',
    'glow@1.0.1',
    'haze@1.0.0',
  ])
  assert.deepEqual(persisted.lifecycle, [])
  assert.deepEqual(slot(persisted, addon.id), bay)
  assert.equal(persisted.active, null)
  assert.equal(persisted.worlds.length, 4)
  assert.ok(persisted.console.some((e) => e.code === 'shutdown'))
  assert.ok(!JSON.stringify(persisted.console).includes(initial))
  await reopened.api('start', home)
  assert.equal((await reopened.api('status')).chat.at(-1).text, 'Hello from agent')
  await reopened.api('start', coast)
  assert.equal((await reopened.api('status')).chat.at(-1).text, 'Coast only')
  await reopened.api('start', addon)
  assert.ok((await reopened.api('status')).resources.some((r) => r.enabled && r.id === paint.id))
  const saved = await reopened.api('export')
  const archive = JSON.parse(saved.subarray(4, 4 + saved.readUInt32BE(0)))
  assert.equal(archive.preview.name, bay.name)
  assert.ok(archive.packages.some((p) => p.namespace === 'tides'))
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
  await mobile.getByRole('button', { name: 'Navigation' }).click()
  await mobile.locator('.n-drawer').getByText('Worlds', { exact: true }).click()
  await mobile.getByRole('button', { name: 'Create world', exact: true }).click()
  const editorTabs = mobile.getByRole('tab')
  await expect(editorTabs).toHaveText(['General', 'Mod settings', 'Resource pack settings'])
  assert.ok(
    await editorTabs.evaluateAll((tabs) => tabs.every((el) => el.scrollWidth <= el.clientWidth)),
  )
  await mobile.keyboard.press('Escape')
  await expect(editorTabs).toHaveCount(0)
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
