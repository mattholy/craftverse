import { expect as assertions } from '@playwright/test'

const expect = assertions.configure({ timeout: 15000 })
const build = 'server:permission:build'
const chat = 'server:permission:chat'

// Both accounts use the same nickname, so select the one in this browser by the entire public key.
export async function memberKey(page) {
  const key = await page.evaluate(
    () => JSON.parse(globalThis.localStorage.getItem('craftverse.visit.multiplayer'))[0],
  )
  return 'player/' + Buffer.from(key, 'base64url').toString('hex')
}

export async function panelMembers({ page, form, other, joinServer, api }) {
  const status = await api('status')
  const id = await memberKey(other.page)
  const first = await memberKey(page)
  expect(id).not.toBe(first)
  expect(status.online).toBe(2)
  expect(status.members.map((p) => p.id).sort()).toEqual([first, id].sort())
  expect(status.chat.some((line) => !line.system && line.text.includes('Hello 你好'))).toBe(true)

  const notice = 'Maintenance <i>soon</i>'
  await api('chat', { text: notice })
  await expect(form.locator('.chat strong').last()).toContainText('服务器公告')
  await expect(other.form.locator('.chat strong').last()).toContainText('Server notice')
  await expect(other.form.locator('.chat strong').last()).toContainText(notice)
  await expect(other.form.locator('.chat i')).toHaveCount(0)

  const moderate = (action, permissions) => api('member', { id, action, permissions })
  const dig = other.form.getByRole('button', { name: 'Dig', exact: true })
  const peers = form.locator('li')
  await expect(dig).toHaveCount(1)
  await moderate('permissions', [])
  await expect(dig).toHaveCount(0)
  await expect(form.getByRole('button', { name: '挖掘', exact: true })).toHaveCount(1)
  await expect(peers).toHaveCount(2)
  const input = other.form.locator('.chat input')
  await input.fill('muted text')
  await input.press('Enter')
  // Leave the same session muted until a later server tick confirms input processing.
  const view = other.form.locator('.replica')
  const tick = Number(await view.getAttribute('data-tick'))
  await expect
    .poll(async () => Number(await view.getAttribute('data-tick')))
    .toBeGreaterThan(tick + 12)
  await moderate('permissions', [build, chat])
  await expect(dig).toHaveCount(1)
  await input.fill('chat restored')
  await input.press('Enter')
  await expect(form.locator('.chat .log')).toContainText('chat restored')
  expect((await api('status')).chat.some((line) => line.text === 'muted text')).toBe(false)

  await moderate('kick')
  await expect(peers).toHaveCount(1)
  await expect(view).toHaveCount(0)
  await moderate('ban')
  await joinServer(other.form)
  await expect(other.form.getByRole('status')).toContainText('banned')
  await expect(peers).toHaveCount(1)
  await moderate('unban')
  await joinServer(other.form)
  await expect(peers).toHaveCount(2)
  await expect(view).toHaveAttribute('data-scope', 'craftverse:world:nether')
  await expect(dig).toHaveCount(1)
  console.log('Same-name members, live grants and mute, server notices, kick, ban and rejoin OK')
}
