import { test, expect } from '@playwright/test'
test.use({ trace: 'off' })
const password = 'offline test fixture'
const click = (page, name) => page.getByRole('button', { name, exact: true }).click()
const card = (page) => page.locator('.card')
const code = (page) => card(page).locator('small').first()
async function create(page, name = 'Alex') {
  await click(page, '创建身份')
  await page.getByLabel('昵称').fill(name)
  await page.getByLabel('本地口令').fill(password)
  await page.getByLabel('确认口令').fill(password)
  await click(page, '保存')
  await expect(card(page)).toContainText(name)
}
test('offline Ed25519 identities survive profile changes, switching and restart', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '本地身份')
  await page.context().setOffline(true)
  await create(page)
  const first = await code(page).innerText()
  expect(first).toMatch(/^[0-9a-f]{16}$/)
  const art = () =>
    card(page)
      .locator('canvas')
      .evaluateAll((nodes) => nodes.map((el) => el.toDataURL()))
  const old = await art()
  await click(page, '修改资料')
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
  await click(page, '切换')
  await expect(code(page)).toHaveText(first)
  await page.context().setOffline(false)
  await page.reload()
  await page.getByRole('button', { name: /身份 · River/ }).click()
  await expect(code(page)).toHaveText(first)
  expect(await art()).toEqual(changed)
})

const passphrase = 'portable fixture only'
async function download(page, button) {
  const [file] = await Promise.all([page.waitForEvent('download'), click(page, button)])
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
  await click(page, '导出身份')
  await page.getByLabel('本地口令').fill(local)
  await page.getByLabel('导出口令').fill(remote)
  await page.getByLabel('确认口令').fill(remote)
  return download(page, '确认并下载身份包')
}
test('requires local proof, separates public appearance and encrypted identity', async ({
  page,
}) => {
  await page.goto('./')
  await click(page, '本地身份')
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
  await click(page, '导出身份')
  await page.getByLabel('本地口令').fill('incorrect password')
  await page.getByLabel('导出口令').fill(passphrase)
  await click(page, '确认并下载身份包')
  await expect(page.getByRole('alert')).toContainText('一致')
  await page.getByLabel('确认口令').fill(passphrase)
  await click(page, '确认并下载身份包')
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
  await click(page, '导入身份')
  await page.locator('input[type=file]').setInputFiles(file)
  await page.getByLabel('导出口令').fill(remote)
  await page.getByLabel('新本地口令').fill(local)
  await page.getByLabel('确认口令').fill(local)
  await click(page, '解锁并预览')
}
test('compares matching keys and allows both conflict choices', async ({ page }) => {
  await page.goto('./')
  await click(page, '本地身份')
  await create(page)
  const original = await code(page).textContent()
  const file = await backup(page)
  await click(page, '修改资料')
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
import { createRequire } from 'node:module'
import { generateKeyPairSync } from 'node:crypto'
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
  await click(page, '本地身份')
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
