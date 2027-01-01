import { expect as assertions } from '@playwright/test'
import { give, state, verifyIdentity } from './multiplayer-identity.mjs'

const expect = assertions.configure({ timeout: 20000 })
const click = (parent, name) => parent.getByRole('button', { name, exact: true }).click()

async function rename(page, name, local) {
  await page.locator('.identity-link').click()
  const active = page.locator('.card[data-current=true]')
  await click(active, '编辑')
  await page.getByLabel('昵称').fill(name)
  await page.getByLabel('本地口令').fill(local)
  await click(page, '保存')
  await expect(active).toContainText(name)
  await click(page, '返回')
}

// Hold one real user action until after replacement, keeping its original transport.
// Never replay it on the new connection. Only the old page is instrumented.
function holdGift(room) {
  const proto = room
    ? globalThis.RTCDataChannel.prototype
    : globalThis.WritableStreamDefaultWriter.prototype
  const method = room ? 'send' : 'write'
  const send = proto[method]
  proto[method] = function (data) {
    const payload = room ? data : new TextDecoder().decode(data)
    if (!payload.includes('"give":')) return send.call(this, data)
    proto[method] = send
    globalThis.releaseGift = async () => {
      delete globalThis.releaseGift
      try {
        await send.call(this, data)
        return 'sent'
      } catch {
        return 'closed'
      }
    }
    if (!room) return Promise.resolve()
  }
}

await verifyIdentity(
  async ({ first, b, c, room, label, count, enter, joinGame, leave, saved, local }) => {
    const peer = await state(c)
    expect(peer.key).not.toBe(saved.key)
    expect(peer.bag).not.toEqual(saved.bag)
    expect(peer.eye).not.toEqual(saved.eye)
    await expect(c.locator('li').filter({ hasText: 'River' })).toHaveCount(count)
    await rename(first, 'Brook', local)
    const a = await enter(first)
    await joinGame(a, 'denied')
    await expect(a.locator('.replica')).toHaveCount(0)
    expect(await state(b)).toEqual(saved)
    await expect(c.locator('li').filter({ hasText: 'Brook' })).toHaveCount(0)

    await b.page().evaluate(holdGift, room)
    await give(b)
    await expect.poll(() => b.page().evaluate(() => typeof globalThis.releaseGift)).toBe('function')
    await joinGame(a, 'takeover')
    await expect(c.locator('li')).toHaveCount(count)
    await expect(c.locator('li').filter({ hasText: 'Brook' })).toHaveCount(1)
    await expect(b.locator('.replica')).toHaveCount(0)
    expect(await b.page().evaluate(() => globalThis.releaseGift())).toBe('closed')
    await expect.poll(() => state(a)).toEqual(saved)
    expect(await state(c)).toEqual(peer)

    // The replacement can still spend from that inventory, once. Confirm the change
    // from the other player's view and on a clean reconnect from the old device.
    await give(a)
    await expect(a.locator('.receipt')).toHaveAttribute('data-result', 'ok')
    await expect.poll(async () => (await state(a)).bag).not.toEqual(saved.bag)
    await expect.poll(async () => (await state(c)).bag).not.toEqual(peer.bag)
    const changed = await state(a)
    expect(Number(changed.last)).toBe(Number(saved.last) + 1)
    await leave(a)
    await expect(c.locator('li')).toHaveCount(count - 1)
    await joinGame(b)
    await expect.poll(() => state(b)).toEqual(changed)
    await rename(first, 'River', local)
    console.log(label, 'independent namesakes, rename, explicit takeover and rejected old write OK')
  },
)
