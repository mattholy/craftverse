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
