import { execFileSync } from 'node:child_process'
import { mkdtempDisposableSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { deploy, snapshot } from '../scripts/pages.mjs'
import { test, expect, chromium } from '@playwright/test'
import { createRequire } from 'node:module'
import { generateKeyPairSync } from 'node:crypto'
test.use({ trace: 'off' })
const password = 'offline test fixture'
const click = (page, name) => page.getByRole('button', { name, exact: true }).click()
const card = (page) => page.locator('.card')
const active = (page) => page.locator('.card[data-current=true]')
const code = (page) => active(page).locator('small').first()
async function create(page, name = 'Alex') {
  await click(page, '创建角色')
  await page.getByLabel('昵称').fill(name)
  await page.getByLabel('本地口令').fill(password)
  await page.getByLabel('确认口令').fill(password)
  await click(page, '保存')
  await expect(active(page)).toContainText(name)
}
test('offline Ed25519 identities survive profile changes, switching and restart', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '登录')
  await page.context().setOffline(true)
  await create(page)
  const first = await code(page).innerText()
  const pub = await download(page, '导出 GPG 公钥')
  expect(pub.name).toMatch(/^[0-9a-f]{40}\.asc$/)
  expect(pub.buffer.toString()).toContain('BEGIN PGP PUBLIC KEY BLOCK')
  expect(first).toMatch(/^[0-9a-f]{16}$/)
  const art = () =>
    active(page)
      .locator('canvas, .skin-preview')
      .evaluateAll((nodes) =>
        nodes.map((el) =>
          el.tagName === 'CANVAS'
            ? el.toDataURL()
            : el.style.getPropertyValue('--pack-player_skin'),
        ),
      )
  const old = await art()
  await click(page, '编辑')
  await page.getByLabel('昵称').fill('River')
  for (const b of await page.getByText('换色').all()) await b.click()
  await page.getByLabel('本地口令').fill(password)
  await click(page, '保存')
  await expect(card(page)).toContainText('River')
  await expect(code(page)).toHaveText(first)
  const changed = await art()
  expect(changed.every((v, i) => v !== old[i])).toBe(true)
  await create(page, 'River')
  await expect(code(page)).not.toHaveText(first)
  const second = await download(page, '导出 GPG 公钥')
  expect(second.name).not.toBe(pub.name)
  await page.locator('.card[data-current=false] .summary').click()
  await expect(code(page)).toHaveText(first)
  await page.context().setOffline(false)
  await page.reload()
  await page.getByRole('button', { name: '角色管理，共 2 个角色' }).click()
  await expect(code(page)).toHaveText(first)
  expect(await art()).toEqual(changed)
  expect((await download(page, '导出 GPG 公钥')).buffer.equals(pub.buffer)).toBe(true)
})

const passphrase = 'portable fixture only'
async function download(page, button) {
  const fromList = button === '导出 GPG 公钥' || button === '仅分享外观'
  if (fromList) await click(active(page), '导出')
  const [file] = await Promise.all([page.waitForEvent('download'), click(page, button)])
  if (fromList) await click(page, '返回')
  const stream = await file.createReadStream()
  const chunks = []
  for await (const part of stream) chunks.push(part)
  return {
    name: file.suggestedFilename(),
    buffer: Buffer.concat(chunks),
    mimeType: 'application/octet-stream',
  }
}
async function backup(page, local = password, remote = passphrase) {
  await click(active(page), '导出')
  await page.getByLabel('本地口令').fill(local)
  await page.getByLabel('导出口令').fill(remote)
  await page.getByLabel('确认口令').fill(remote)
  return download(page, '确认并下载角色包')
}
test('requires local proof, separates public appearance and encrypted identity', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '登录')
  await create(page, '测试昵称')
  const original = await code(page).textContent()
  const look = JSON.parse((await download(page, '仅分享外观')).buffer)
  expect(Object.keys(look).sort()).toEqual([
    'avatar',
    'model',
    'name',
    'revision',
    'skin',
    'version',
  ])
  expect(look.name).toBe('测试昵称')
  await click(active(page), '导出')
  await page.getByLabel('本地口令').fill('incorrect password')
  await page.getByLabel('导出口令').fill(passphrase)
  await click(page, '确认并下载角色包')
  await expect(page.getByRole('alert')).toContainText('一致')
  await page.getByLabel('确认口令').fill(passphrase)
  await click(page, '确认并下载角色包')
  await expect(page.getByRole('alert')).toContainText('无法解锁')
  await click(page, '返回')
  await expect(code(page)).toHaveText(original)
  const file = await backup(page)
  expect(file.name).toBe(original + '.cvidentity')
  const token = file.buffer.toString()
  expect(token.split('.')).toHaveLength(5)
  for (const value of [password, passphrase, '测试昵称', look.avatar, look.skin, original])
    expect(token.includes(value)).toBe(false)
})

const newPassword = 'different local fixture'
async function inspect(page, file, remote = passphrase, local = newPassword) {
  await click(page, '导入角色')
  await page.locator('input[type=file]').setInputFiles(file)
  await page.getByLabel('导出口令').fill(remote)
  await page.getByLabel('新本地口令').fill(local)
  await page.getByLabel('确认口令').fill(local)
  await click(page, '解锁并预览')
}
test('compares matching keys and allows both conflict choices', async ({ page }) => {
  await page.goto('./')
  await click(page, '登录')
  await create(page)
  const original = await code(page).textContent()
  const file = await backup(page)
  await click(page, '编辑')
  await page.getByLabel('昵称').fill('River')
  await page.getByLabel('本地口令').fill(password)
  await click(page, '保存')
  await expect(card(page)).toContainText('River')
  await inspect(page, file)
  await expect(card(page)).toHaveCount(2)
  await expect(card(page).first()).toContainText('Alex')
  await expect(card(page).last()).toContainText('River')
  await click(page, '保留本地资料')
  await expect(card(page)).toContainText('River')
  await inspect(page, file)
  await click(page, '恢复包内资料')
  await expect(card(page)).toHaveCount(1)
  await expect(card(page)).toContainText('Alex')
  await expect(code(page)).toHaveText(original)
  await backup(page, newPassword)
})
const { CompactEncrypt, compactDecrypt } = createRequire(
  new URL('../game/client/package.json', import.meta.url),
)('jose')
async function decode(file, secret = passphrase) {
  const { plaintext } = await compactDecrypt(file.buffer.toString(), Buffer.from(secret), {
    keyManagementAlgorithms: ['PBES2-HS512+A256KW'],
    maxPBES2Count: 600000,
  })
  return JSON.parse(Buffer.from(plaintext).toString())
}
// Valid authenticated containers whose contents must still be rejected.
async function fixture(data) {
  const token = await new CompactEncrypt(Buffer.from(JSON.stringify(data)))
    .setProtectedHeader({ alg: 'PBES2-HS512+A256KW', enc: 'A256GCM', typ: 'cvidentity-v1' })
    .setKeyManagementParameters({ p2c: 600000 })
    .encrypt(Buffer.from(passphrase))
  return {
    name: 'fixture.cvidentity',
    buffer: Buffer.from(token),
    mimeType: 'application/octet-stream',
  }
}
test('invalid imports never replace a local identity', async ({ page }) => {
  await page.goto('./')
  await click(page, '登录')
  await create(page)
  const file = await backup(page)
  const original = await code(page).textContent()
  const data = await decode(file)
  const different = generateKeyPairSync('ed25519')
    .privateKey.export({ type: 'pkcs8', format: 'der' })
    .toString('base64url')
  for (const [input, secret] of [
    [file, 'wrong secret'],
    [{ ...file, buffer: file.buffer.subarray(0, -12) }],
    [{ ...file, buffer: Buffer.alloc(98305) }],
    [await fixture({ ...data, privateKey: different })],
    [await fixture({ ...data, gpgPrivate: 'broken' })],
    [await fixture({ ...data, profile: { ...data.profile, skin: 'broken' } })],
    [await fixture({ ...data, algorithm: 'unknown' })],
    [await fixture({ ...data, fingerprint: 'wrong' })],
  ]) {
    await inspect(page, input, secret)
    await expect(page.getByRole('alert')).toContainText('无法导入')
    await click(page, '返回')
    await expect(code(page)).toHaveText(original)
  }
  await backup(page)
})

// The default origin is served entirely from the release adapter's local site.
// A deployed build can be exercised explicitly without a publishing credential.
async function pagesSource(page, baseURL) {
  if (process.env.CV_IDENTITY_PAGES_URL) {
    await page.goto(process.env.CV_IDENTITY_PAGES_URL)
    return
  }
  const sha =
    process.env.GITHUB_SHA ??
    execFileSync('git', ['rev-parse', 'HEAD'], { encoding: 'utf8' }).trim()
  const artifact = snapshot(
    'game/client/dist',
    process.env.CV_VERSION ?? 'v2026.12.30-dev.001',
    sha,
  )
  const site = await deploy(
    { name: 'push', ref: 'refs/heads/main', sha },
    artifact,
    {
      CLOUDFLARE_ACCOUNT_ID: 'fixture-account',
      CLOUDFLARE_API_TOKEN: 'fixture-token',
      PAGES_PROJECT: 'fixture-site',
    },
    { publish: ({ site }) => site },
  )
  const origin = 'https://pages.test' + new URL(baseURL).pathname
  await page.context().route(origin + '**', (route) => {
    const path = route.request().url().slice(origin.length) || 'index.html'
    const body = site.get(path)
    if (!body) return route.fulfill({ status: 404 })
    const contentType = {
      js: 'text/javascript',
      css: 'text/css',
      wasm: 'application/wasm',
      svg: 'image/svg+xml',
      png: 'image/png',
      html: 'text/html',
      json: 'application/json',
    }[path.split('.').pop()]
    return route.fulfill({ body, contentType })
  })
  await page.goto(origin)
}

async function persistent(dir, baseURL, action) {
  const context = await chromium.launchPersistentContext(dir, {
    locale: 'zh-CN',
    channel: process.env.CV_EDGE === '1' ? 'msedge' : undefined,
  })
  try {
    const page = await context.newPage()
    await page.goto(baseURL)
    await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
    await context.setOffline(true)
    return await action(page)
  } finally {
    await context.close()
  }
}

async function authenticate(page, identity) {
  const input = Buffer.concat([
    Buffer.from(identity.publicKey, 'base64url'),
    Buffer.from(identity.fingerprint, 'hex'),
  ])
  const probe = (bytes) =>
    execFileSync(
      'cargo',
      ['run', '--locked', '--quiet', '-p', 'craftverse-engine', '--example', 'identity_probe'],
      { input: bytes },
    )
  const challenge = probe(input)
  const proof = await page.evaluate(
    async ({ pkcs8, message }) => {
      const key = await crypto.subtle.importKey('pkcs8', Uint8Array.from(pkcs8), 'Ed25519', false, [
        'sign',
      ])
      return Array.from(
        new Uint8Array(await crypto.subtle.sign('Ed25519', key, Uint8Array.from(message))),
      )
    },
    {
      pkcs8: Array.from(Buffer.from(identity.privateKey, 'base64url')),
      message: Array.from(challenge),
    },
  )
  probe(Buffer.concat([input, Buffer.from(proof)]))
}

test('Pages to offline self-host, browser restart, fresh profile and Rust proof', async ({
  browser,
  baseURL,
}) => {
  test.setTimeout(180000)
  const a = await browser.newPage({ locale: 'zh-CN' })
  let first
  try {
    await pagesSource(a, baseURL)
    await expect(a.locator('footer')).toHaveAttribute('data-state', 'ready')
    await click(a, '登录')
    await create(a, 'Juniper')
    // Use a custom image so falling back to built-in artwork cannot pass.
    const art = await a.evaluate(() => {
      const el = globalThis.document.createElement('canvas')
      el.width = el.height = 64
      const ctx = el.getContext('2d')
      ctx.fillStyle = '#34885b'
      ctx.fillRect(0, 0, 64, 64)
      return el.toDataURL().split(',')[1]
    })
    await click(a, '编辑')
    await a
      .locator('input[type=file]')
      .first()
      .setInputFiles({
        name: 'custom.png',
        mimeType: 'image/png',
        buffer: Buffer.from(art, 'base64'),
      })
    await a.getByLabel('本地口令').fill(password)
    await click(a, '保存')
    await expect(card(a)).toBeVisible()
    first = await backup(a)
  } finally {
    await a.close()
  }
  const source = await decode(first)
  expect(Buffer.from(source.profile.avatar, 'base64url').subarray(0, 4).toString('hex')).toBe(
    '34885bff',
  )
  const dir = mkdtempDisposableSync(join(tmpdir(), 'cv-identity-'))
  const nextSecret = 'second portable fixture'
  try {
    await persistent(dir.path, baseURL, async (b) => {
      await click(b, '登录')
      await inspect(b, first)
      await click(b, '确认导入')
      await expect(code(b)).toHaveText(source.fingerprint)
      await expect(b.getByText('编辑')).toBeVisible()
    })
    const second = await persistent(dir.path, baseURL, async (b) => {
      await b.getByRole('button', { name: '角色管理，共 1 个角色' }).click()
      await expect(code(b)).toHaveText(source.fingerprint)
      return backup(b, newPassword, nextSecret)
    })
    expect(second.buffer.equals(first.buffer)).toBe(false)
    const renewed = await decode(second, nextSecret)
    expect(renewed.publicKey).toBe(source.publicKey)
    expect(source.gpgPrivate).toBeTruthy()
    expect(renewed.gpgPrivate === source.gpgPrivate).toBe(true)
    expect(renewed.profile).toEqual(source.profile)
    await persistent('', baseURL, async (c) => {
      await click(c, '登录')
      await create(c, 'Juniper')
      const other = await code(c).innerText()
      await inspect(c, second, nextSecret)
      await click(c, '确认导入')
      await expect(code(c)).toHaveText(source.fingerprint)
      await expect(c.locator('.card[data-current=false]')).toContainText(other)
      const restored = await decode(await backup(c, newPassword))
      expect(restored.publicKey).toBe(source.publicKey)
      expect(restored.profile).toEqual(source.profile)
      await authenticate(c, restored)
    })
  } finally {
    dir.remove()
  }
})
test('translates the offline import form and an existing error without exposing raw failures', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '登录')
  await click(page, '导入角色')
  await page.locator('input[type=file]').setInputFiles({
    name: 'bad.cvidentity',
    mimeType: 'application/octet-stream',
    buffer: Buffer.alloc(3),
  })
  await click(page, '解锁并预览')
  const language = (tag) =>
    page.evaluate((locale) => {
      Object.defineProperty(navigator, 'languages', { configurable: true, value: [locale] })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
  await language('en-GB')
  await expect(page.getByRole('alert')).toContainText('matching passwords')
  await expect(page.locator('main')).not.toContainText(/\p{Script=Han}/u)
  await language('fr-FR')
  await expect(page.getByRole('alert')).toContainText('两次输入')
})

test('character deletion checks the selected revision and updates the active character and count', async ({
  page,
  context,
}) => {
  await page.goto('./')
  await click(page, '登录')
  await create(page, 'River')
  const first = await code(page).innerText()
  await create(page, 'River')
  const second = await code(page).innerText()
  expect(second).not.toBe(first)
  const other = page.locator('.card[data-current=false]')
  await expect(other.locator('.character-actions button')).toHaveText(['导出', '编辑', '删除'])
  await click(other, '删除')
  await expect(card(page)).toContainText(first)
  await click(page, '返回')
  await expect(code(page)).toHaveText(second)
  await click(active(page), '删除')
  const tab = await context.newPage()
  await tab.goto('./')
  await click(tab, '角色管理，共 2 个角色')
  await click(active(tab), '编辑')
  await tab.getByLabel('昵称').fill('Meadow')
  await tab.getByLabel('本地口令').fill(password)
  await click(tab, '保存')
  await expect(active(tab)).toContainText('Meadow')
  await tab.close()
  await click(page, '确认删除')
  await expect(page.getByRole('alert')).toBeVisible()
  await page.reload()
  await click(page, '角色管理，共 2 个角色')
  await expect(active(page)).toContainText('Meadow')
  await click(active(page), '删除')
  await click(page, '确认删除')
  await expect(code(page)).toHaveText(first)
  await click(page, '返回')
  await click(page, '角色管理，共 1 个角色')
  await click(active(page), '删除')
  await click(page, '确认删除')
  await expect(page.getByText(/还没有角色/)).toBeVisible()
  await click(page, '返回')
  await expect(page.getByRole('button', { name: '单人游戏' })).toBeDisabled()
  await expect(page.getByRole('button', { name: '多人游戏' })).toBeDisabled()
  await page.reload()
  await click(page, '登录')
  await expect(page.getByText(/还没有角色/)).toBeVisible()
})

test('skin upload validates base faces and changes the live model without replacing the avatar', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '登录')
  await click(page, '创建角色')
  const slider = page.getByRole('slider')
  await expect(slider.locator('.skin-face')).toHaveCount(36)
  const texture = () => slider.evaluate((el) => el.style.getPropertyValue('--pack-player_skin'))
  const old = await texture()
  const avatar = () => page.locator('.characters canvas').evaluate((el) => el.toDataURL())
  const originalAvatar = await avatar()
  const save = await page.getByRole('button', { name: '保存' }).boundingBox()
  const back = await page.getByRole('button', { name: '返回' }).boundingBox()
  expect(save.y).toBe(back.y)
  expect(save.x).toBeLessThan(back.x)
  await slider.press('ArrowRight')
  await expect(slider).toHaveAttribute('aria-valuenow', '349')
  async function upload(mode) {
    const data = await page.evaluate((mode) => {
      const canvas = globalThis.document.createElement('canvas')
      canvas.width = mode === 'size' ? 32 : 64
      canvas.height = 64
      const ctx = canvas.getContext('2d')
      ctx.fillStyle = '#358867'
      ctx.fillRect(0, 0, 64, 64)
      ctx.clearRect(32, 0, 32, 16)
      ctx.clearRect(0, 32, 64, 16)
      if (mode === 'slim') ctx.clearRect(54, 20, 2, 12)
      if (mode === 'invalid') ctx.clearRect(12, 12, 1, 1)
      if (mode === 'blank') ctx.clearRect(0, 0, 64, 64)
      return canvas.toDataURL().split(',')[1]
    }, mode)
    await page.getByRole('button', { name: '皮肤', exact: true }).setInputFiles({
      name: 'test.png',
      mimeType: 'image/png',
      buffer: Buffer.from(data, 'base64'),
    })
  }
  await upload('size')
  await expect(page.getByRole('alert')).toContainText('尺寸')
  for (const mode of ['invalid', 'blank']) {
    await upload(mode)
    await expect(page.getByRole('alert')).toContainText('底层')
    expect(await texture()).toBe(old)
  }
  await upload('slim')
  await expect(page.getByLabel('模型')).toHaveValue('slim')
  await expect(page.getByRole('alert')).toHaveCount(0)
  expect(await texture()).not.toBe(old)
  await page.getByLabel('模型').selectOption('classic')
  await expect(page.getByRole('button', { name: '保存' })).toBeDisabled()
  await upload('wide')
  await expect(page.getByRole('button', { name: '保存' })).toBeEnabled()
  const next = await texture()
  await page.getByLabel('昵称').fill('Birch')
  await page.getByLabel('本地口令').fill(password)
  await page.getByLabel('确认口令').fill(password)
  await click(page, '保存')
  await expect(active(page)).toContainText('Birch')
  expect(await texture()).toBe(next)
  expect(await avatar()).toBe(originalAvatar)
})
