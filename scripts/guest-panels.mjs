import { expect as assertions } from '@playwright/test'
import { ensureCharacter, openPause, openWorldList } from '../tests/play-helpers.js'
import { memberKey } from './panel-members.mjs'

const expect = assertions.configure({ timeout: 15000 })
const panel = (view) => view.locator('[data-block-panel]')
const bar = (view, i) => panel(view).locator('.bar button').nth(i)
const first = (view) => panel(view).locator('.workspace button').first()
const output = (view) => panel(view).locator('.output button')
const item = (view, name) => view.locator(`[data-hotbar][data-item="harbor:item:${name}"]`)
const shift = { modifiers: ['Shift'] }

async function received(view, serial, result) {
  await expect(view).toHaveAttribute('data-last', String(serial))
  await expect(view).toHaveAttribute('data-pending', 'false')
  const receipt = view.locator('.receipt')
  await expect(receipt).toHaveAttribute('data-result', result)
  return receipt.getAttribute('data-result')
}
async function press(view, button, options) {
  const serial = Number(await view.getAttribute('data-last')) + 1
  await button.click(options)
  await received(view, serial, 'ok')
}
async function turn(view, movementX, movementY, target) {
  await view.locator('canvas').dispatchEvent('pointermove', { buttons: 1, movementX, movementY })
  await expect(view).toHaveAttribute('data-target', target)
}
async function place(view, i) {
  await view.locator(`[data-hotbar="${i}"]`).click()
  await press(view, view.getByRole('button', { name: 'Place', exact: true }))
  await expect(view.locator(`[data-hotbar="${i}"]`)).not.toHaveAttribute('data-item', /./)
}
async function open(view, target, block) {
  await expect(view).toHaveAttribute('data-target', target)
  await press(view, view.locator('button[data-use]'))
  await expect(panel(view)).toHaveAttribute('data-block', 'harbor:block:' + block)
}
async function close(view) {
  await press(view, panel(view).locator('header button'))
  await expect(panel(view)).toHaveCount(0)
}

// Hold one real UI request on its reliable channel. Both clients can now act
// on the same visible stack before either host response updates the other UI.
async function hold(view, button, room, options = shift) {
  await view.page().evaluate((room) => {
    const proto = room
      ? globalThis.RTCDataChannel.prototype
      : globalThis.WritableStreamDefaultWriter.prototype
    const method = room ? 'send' : 'write'
    const send = proto[method]
    proto[method] = function (frame) {
      const text = room ? frame : new TextDecoder().decode(frame.subarray(2))
      if (!text.includes('"table"')) return send.call(this, frame)
      proto[method] = send
      const order = JSON.parse(text)
      // Observe accepted serials and the presence of private panel data on
      // the wire, even when a revoked visitor has no dialog to render.
      const parse = JSON.parse
      globalThis.receipts = []
      globalThis.panelShared = undefined
      JSON.parse = function (...args) {
        const data = parse(...args)
        if (data?.last === order.n) {
          if (data.receipt) globalThis.receipts.push(data.receipt)
          if ('panel' in data) globalThis.panelShared = data.panel !== null
        }
        return data
      }
      globalThis.releaseTransfer = async (tick, duplicate) => {
        // Only refresh the envelope clock. In particular, keep the original
        // panel revision even when the hopper has since changed the stack.
        const packet = JSON.stringify({ ...order, tick })
        const bytes = new TextEncoder().encode(packet)
        const payload = room
          ? packet
          : Uint8Array.of(bytes.length >> 8, bytes.length & 255, ...bytes)
        await send.call(this, payload)
        if (duplicate) await send.call(this, payload)
        return order.n
      }
      globalThis.endTransfer = () => {
        JSON.parse = parse
        delete globalThis.releaseTransfer
      }
      if (!room) return Promise.resolve()
    }
  }, room)
  await button.click(options)
  await expect(view).toHaveAttribute('data-pending', 'true')
}
async function release(view, expected, duplicate = false) {
  const serial = await view.evaluate(
    (el, duplicate) => globalThis.releaseTransfer(Number(el.dataset.tick), duplicate),
    duplicate,
  )
  const result = await received(view, serial, expected)
  await expect
    .poll(() => view.page().evaluate(() => globalThis.receipts))
    .toEqual(duplicate ? [result, result] : [result])
  await expect
    .poll(() => view.page().evaluate(() => globalThis.panelShared))
    .toBe(result !== 'denied')
  await view.page().evaluate(() => globalThis.endTransfer())
  return result
}

async function mineLocker(a, b) {
  await a.page().bringToFront()
  const dig = a.locator('button[data-dig]')
  const mouse = a.page().mouse
  const locker = '-2042,101,-1016,1,0,0'
  const ground = '-2042,100,-1016,0,1,0'
  for (const v of [a, b]) {
    await expect(v).toHaveAttribute('data-target', locker)
    await expect(item(v, 'locker')).toHaveCount(0)
  }
  // Observe server progress, release early, then hold again until both rays
  // see the ground. The first attempt should neither yield nor remove a locker.
  for (const finish of [false, true]) {
    await expect(dig).toBeEnabled()
    await dig.hover()
    await mouse.down()
    try {
      // Release above 40%, then require a fresh start below 40%.
      await expect(a).toHaveAttribute('data-mining', finish ? /^(?:[1-9]|[1-3]\d)$/ : /^[4-9]\d$/)
      await expect(b).toHaveAttribute('data-mining', '0')
      if (finish) await expect(a).toHaveAttribute('data-target', ground)
    } finally {
      await mouse.up()
    }
    await expect(a).toHaveAttribute('data-mining', '0')
    await expect(b).toHaveAttribute('data-target', finish ? ground : locker)
    if (!finish) {
      await expect(a).toHaveAttribute('data-target', locker)
      await expect(item(a, 'locker')).toHaveCount(0)
    }
  }
  await expect(item(a, 'locker')).toHaveAttribute('data-count', '1')
  await expect(item(b, 'locker')).toHaveCount(0)
  await expect(item(b, 'key')).toHaveAttribute('data-count', '3')
}

async function exercise([a, b], room, permit, reconnect) {
  const both = (run) => Promise.all([a, b].map(run))
  await both(async (view) => {
    await expect(item(view, 'locker')).toHaveAttribute('data-hotbar', '0')
    await expect(view).toHaveAttribute('data-target', '-2039,101,-1016,0,1,0')
  })
  await place(a, 0)
  await both((v) => open(v, '-2039,102,-1016,-1,0,0', 'locker'))
  await press(a, bar(a, 7), shift)
  await both(async (v) => {
    await expect(first(v)).toHaveAccessibleName(/strand.*× 1/)
    await hold(v, first(v), room)
  })
  const race = await both((v) => release(v, /^(ok|rejected)$/, true))
  expect(race.sort()).toEqual(['ok', 'rejected'])
  await both((v) => expect(first(v)).not.toHaveAccessibleName(/strand/))
  await both(close)
  const counts = await both((v) =>
    item(v, 'strand').evaluateAll((slots) =>
      slots.reduce((n, slot) => n + Number(slot.dataset.count), 0),
    ),
  )
  expect(counts[0] + counts[1]).toBe(2)

  // The workbench shares a location, but each user owns their grid and cursor.
  await both((v) => turn(v, 314, 0, '-2040,101,-1015,0,1,0'))
  await place(a, 1)
  await both((v) => open(v, '-2040,102,-1015,0,0,-1', 'bench'))
  async function recipe(v) {
    await panel(v).locator('.recipe-toggle').click()
    await press(v, panel(v).locator('.results button.available'))
    await expect(output(v)).toBeEnabled()
  }
  await recipe(a)
  await expect(output(b)).toBeDisabled()
  await recipe(b)
  await press(b, bar(b, 1))
  await expect(panel(b).locator('.table-cursor')).toHaveAccessibleName(/bench/)
  await hold(b, first(b), room, {})
  await permit(false)
  await expect(panel(b)).toHaveCount(0)
  await expect(b.locator('[data-use]')).toHaveCount(0)
  await release(b, 'denied')
  await permit(true)
  await expect(item(b, 'bench')).toHaveAttribute('data-count', '1')
  await expect(item(b, 'wrap')).toHaveAttribute('data-count', '1')
  await expect(panel(b)).toHaveCount(0)
  await press(a, output(a), shift)
  await close(a)
  await expect(item(a, 'latch')).toHaveAttribute('data-count', '1')
  await expect(item(a, 'wrap')).toHaveCount(0)

  // Stack a kiln above a duct. It fires three keys and moves one per interval.
  await both((v) => turn(v, 314, 0, '-2043,100,-1016,0,1,0'))
  await place(a, 3)
  await both((v) => turn(v, 0, -56, '-2043,101,-1016,0,1,0'))
  await place(a, 2)
  await both((v) => open(v, '-2043,102,-1016,1,0,0', 'kiln'))
  await press(a, bar(a, 4), shift)
  await press(a, bar(a, 5), shift)
  await both((v) => expect(output(v)).toHaveAccessibleName(/key.*× 2/))
  await hold(a, output(a), room)
  await expect(output(b)).toHaveAccessibleName(/key.*× 1/)
  await release(a, 'rejected')
  await press(b, output(b), shift)
  await both(close)
  await expect(item(a, 'key')).toHaveCount(0)
  await expect(item(b, 'key')).toHaveAttribute('data-count', '1')

  // Put a second locker downstream. The two extracted keys have to reach it.
  await both((v) => turn(v, 0, 90, '-2042,100,-1016,0,1,0'))
  await place(b, 0)
  await both((v) => open(v, '-2042,101,-1016,1,0,0', 'locker'))
  await both((v) => expect(first(v)).toHaveAccessibleName(/key.*× 2/))
  await press(b, first(b))
  await expect(panel(b).locator('.table-cursor')).toHaveAccessibleName(/key.*× 2/)
  const serial = await b.getAttribute('data-last')
  await reconnect()
  await expect(b).toHaveAttribute('data-last', serial)
  await expect(panel(b)).toHaveCount(0)
  await expect(item(b, 'key')).toHaveAttribute('data-count', '3')
  await expect(first(a)).not.toHaveAccessibleName(/key/)
  await close(a)
  await mineLocker(a, b)
  console.log(
    room ? 'WebRTC' : 'WebTransport',
    'survival guests: last item, duplicate, private grid, revoke, hopper, cursor recovery and held mining OK',
  )
}

export async function guestPanels({ origin, address, api, joinServer, owner, other }) {
  const guests = await Promise.all(
    [owner, other].map(async (source) => {
      const context = await source
        .context()
        .browser()
        .newContext({ locale: 'en-US', baseURL: origin })
      context.setDefaultTimeout(15000)
      const page = await context.newPage()
      page.on('pageerror', (e) => console.error(e.message))
      return page
    }),
  )
  const views = guests.map((page) => page.locator('.replica'))
  const url = origin + '/?profile=harbor'
  try {
    for (const room of [false, true]) {
      if (room) {
        await owner.goto(url)
        await openWorldList(owner)
        await owner.getByText('新建世界').click()
        await owner.getByLabel('世界名称').fill('harbor')
        await owner.getByLabel('种子').fill('42')
        await owner.getByLabel('模式').selectOption('survival')
        await owner.getByText('创建', { exact: true }).click()
        await openPause(owner)
        await owner.locator('.multiplayer-settings').click()
        await owner.locator('.share').click()
      }
      async function join(i) {
        const page = guests[i]
        await page.goto(url)
        await ensureCharacter(page, ['Sand', 'Tide'][i])
        await page.getByRole('button', { name: 'Multiplayer' }).click()
        if (room) {
          await page.getByRole('button', { name: 'Friend room' }).click()
          const guest = page.locator('.invitation')
          await guest
            .getByLabel('Invitation code')
            .fill(await owner.locator('.room-code').innerText())
          await guest.locator('input[type=password]').fill('world fixture only')
          await guest.getByRole('button', { name: 'Join room' }).click()
          await owner.locator('.admit').getByText('允许建造').click({ timeout: 20000 })
        } else {
          const form = page.locator('.server')
          await form.getByLabel('Local server address').fill(address)
          await joinServer(form)
        }
        await expect(views[i]).toHaveAttribute('data-scope', 'harbor:world:inlet')
        await expect(views[i]).toHaveAttribute('data-sum', /^\d+$/)
      }
      await join(0)
      await join(1)
      async function permit(build) {
        if (room) {
          await owner
            .locator('[data-room-member]')
            .filter({ hasText: 'Tide' })
            .locator('input[type=checkbox]')
            .setChecked(build)
        } else {
          await api('member', {
            id: await memberKey(guests[1]),
            action: 'permissions',
            permissions: build ? ['server:permission:build', 'server:permission:chat'] : [],
          })
        }
      }
      await exercise(views, room, permit, async () => {
        // Drop the connection without a close-panel or leave command.
        await guests[1].goto('about:blank')
        await expect(guests[0].locator('.server li, .invitation li')).toHaveCount(room ? 2 : 1)
        await join(1)
      })
      await Promise.all(guests.map((page) => page.goto('about:blank')))
    }
    await owner.keyboard.press('Escape')
    await owner.getByRole('button', { name: '保存并返回主菜单' }).click()
    await expect(owner.locator('.session')).toHaveCount(0)
  } finally {
    await Promise.all(guests.map((page) => page.context().close()))
  }
}
