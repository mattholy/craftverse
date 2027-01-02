import { test, expect } from '@playwright/test'
import { openPause, pauseHost, simulateLock, openWorldList, selectWorld } from './play-helpers.js'
import { offlineShoal } from './offline-shoal.js'

test.skip(!process.env.CV_GAME_CONFIG, 'Requires the host profiles from tests/fixtures/games.json')
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : undefined,
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
test.beforeEach(async ({ page }) => {
  if (process.env.CV_OFFLINE === '1') {
    await page.goto('./')
    await page.evaluate(async () => {
      await navigator.serviceWorker.ready
    })
    await page.context().setOffline(true)
  }
  await simulateLock(page)
  await page.setViewportSize({ width: 1440, height: 940 })
})

async function enter(page, name, invalid = false) {
  await selectWorld(page, name)
  await page.getByText('进入', { exact: true }).click()
  await waitForWorld(page, invalid)
}
async function waitForWorld(page, invalid = false) {
  if (invalid) {
    await expect(page.getByRole('alert')).toBeVisible()
    return
  }
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
}
async function create(page, profile, invalid = false) {
  await page.goto('./?profile=' + profile)
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(profile)
  await page.getByLabel('种子').fill('42')
  await page.getByText('创建', { exact: true }).click()
  await waitForWorld(page, invalid)
}
async function leave(page) {
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.getByText('单人游戏')).toBeVisible()
}
async function saved(page, name) {
  return page.evaluate(async (name) => {
    const dir = await navigator.storage.getDirectory()
    for await (const [file, handle] of dir.entries()) {
      if (!file.endsWith('.json')) continue
      const world = JSON.parse(await (await handle.getFile()).text())
      if (world.name !== name) continue
      const { lock, records, recipe } = world.save
      const read = async (key) =>
        JSON.parse(
          await (
            await (
              await dir.getFileHandle('craftverse-' + world.id + '-' + records[key] + '.dat')
            ).getFile()
          ).text(),
        )
      return {
        lock: JSON.parse(lock),
        recipe: JSON.parse(recipe),
        player: await read(Object.keys(records).find((k) => k.startsWith('player/'))),
        region: await read(Object.keys(records).find((k) => k.startsWith('surface/'))),
      }
    }
    throw new Error(name)
  }, name)
}
async function moveOne(page, from, to, group = 'grid') {
  const slot = page.locator('.backpack .cell').nth(from)
  await slot.click()
  await page
    .locator('.' + group + ' .cell')
    .nth(to)
    .click({ button: 'right' })
  if (await page.locator('.carried').count()) await slot.click()
}
async function place(page, id, label, rgb) {
  const catalog = await page.locator('.to-catalog').isVisible()
  if (catalog) {
    await page.locator('.to-catalog').click()
    await page.locator('.search-tab').click()
  }
  await page.getByRole('textbox').fill(id)
  const choice = page.locator('.choices button')
  await expect(choice).toHaveText(label)
  await expect(choice.locator('i')).toHaveCSS('color', rgb)
  if (catalog) {
    await choice.press('1')
    await page.keyboard.press('Escape')
  } else await choice.click()
  await expect(page.locator('.hotbar strong')).toHaveText(label)
  const canvas = page.locator('canvas')
  await canvas.click()
  await page.mouse.click(720, 470, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  const wall = Number((await canvas.getAttribute('data-target')).split(',')[0])
  const x = () => canvas.evaluate((el) => Number(el.dataset.eye.split(',')[0]))
  const start = await x()
  await page.keyboard.down('w')
  try {
    await expect.poll(x, { timeout: 15000 }).toBeGreaterThan(wall - 0.4)
    await page.waitForTimeout(300)
    expect(await x()).toBeCloseTo(wall - 0.3, 1)
    expect(await x()).toBeGreaterThan(start)
  } finally {
    await page.keyboard.up('w')
  }
  await page.keyboard.press('Escape')
  await leave(page)
}
for (const profile of ['bay', 'reverse'])
  test('data extension crafts, collides and reloads · ' + profile, async ({ page }) => {
    // Includes two complete world loads and a refused dependency on software WebGPU.
    if (!process.env.CV_EDGE) test.setTimeout(60000)
    await create(page, profile)
    await page.keyboard.press('e')
    await page.locator('.personal-tab').click()
    await expect(page.locator('.recipes')).toHaveCount(0)
    await moveOne(page, 1, 0)
    await expect(page.locator('.craft')).toBeDisabled()
    await moveOne(page, 2, 1)
    await expect(page.locator('.craft')).toHaveText('合成 潮光砖 × 1')
    await page.locator('.craft').click()
    await expect(page.locator('.backpack .cell').nth(7)).toHaveAccessibleName(/潮光砖 × 1/)
    await place(page, 'bay:item:brick', '潮光砖', 'rgb(65, 222, 209)')
    const world = await saved(page, profile)
    expect(world.region[1][0][1]).toEqual({
      id: 'bay:block:brick',
      properties: { facing: 'east', finish: 'polished' },
    })
    expect(world.player.slots[0]).toBe('bay:item:brick')
    expect(world.player.backpack.slice(1, 3).map((s) => s.count)).toEqual([7, 7])
    await create(page, 'missing', true)
    await leave(page)
    await page.goto('./')
    await enter(page, profile)
    await expect(page.locator('.hotbar strong')).toHaveText('潮光砖')
    await page.keyboard.press('e')
    await page.locator('.personal-tab').click()
    await expect(page.locator('.backpack .cell').nth(7)).toHaveAccessibleName(/潮光砖 × 1/)
    await page.keyboard.press('Escape')
    await leave(page)
    const reopened = await saved(page, profile)
    const before = JSON.parse(world.player.body)
    const after = JSON.parse(reopened.player.body)
    const active = before.journey.active
    expect(after.journey.ticks[active] ?? 0).toBeGreaterThanOrEqual(
      before.journey.ticks[active] ?? 0,
    )
    before.journey.ticks = { ...before.journey.ticks, [active]: after.journey.ticks[active] }
    expect({ ...reopened, player: { ...reopened.player, body: after } }).toEqual({
      ...world,
      player: { ...world.player, body: before },
    })
  })

test('standalone coast builds, presses and reopens without the default game', async ({ page }) => {
  if (!process.env.CV_EDGE) test.setTimeout(60000)
  const packs = new Set()
  page.on('request', (request) => {
    const match = /cv-pack-([a-f0-9]{64})/.exec(request.url())
    if (match) packs.add(match[1])
  })
  await create(page, 'coast')
  await expect(page.locator('canvas')).toHaveAttribute('data-eye', /^-2039\.5,101\.62/)
  await page.keyboard.press('e')
  await expect(page.locator('.session')).toHaveAttribute('data-theme', 'coast')
  await expect(page.locator('.kiln')).toHaveAccessibleName('压盐机')
  await expect(page.locator('.kiln .cell')).toHaveCount(1)
  await expect(page.locator('.choices button')).toHaveCount(1)
  await expect(page.locator('[data-panel^="craftverse:"]')).toHaveCount(0)
  await page.locator('.backpack .cell').first().click()
  await page.locator('.grid .cell').first().click()
  await expect(page.locator('.craft')).toHaveText('合成 海盐砖 × 1')
  await page.locator('.craft').click()
  await page.locator('.grid .cell').first().click()
  await page.locator('.backpack .cell').nth(2).click()
  await moveOne(page, 2, 0, 'kiln')
  await moveOne(page, 2, 0, 'kiln')
  // The inventory pauses the simulation. Give slow renderers more live
  // ticks between checks instead of waiting for a paused press to finish.
  await expect
    .poll(
      async () => {
        await page.keyboard.press('Escape')
        await page.waitForTimeout(500)
        await page.keyboard.press('e')
        return page.locator('.collect').isEnabled()
      },
      { timeout: 10000 },
    )
    .toBe(true)
  await expect(page.locator('.collect')).toHaveText('取出 海盐砖 × 1')
  await page.locator('.collect').click()
  await expect(page.locator('.collect')).toBeDisabled()
  await place(page, 'coast:item:salt_brick', '海盐砖', 'rgb(184, 223, 228)')
  const world = await saved(page, 'coast')
  expect(world.lock.packages.map((p) => p.id)).toEqual(['coast'])
  expect(world.recipe.instance).toBe('coast:world:inlet')
  expect(world.player.backpack[0]).toEqual({ item: 'coast:item:salt_brick', count: 2 })
  expect(world.region[1][0][1]).toEqual({
    id: 'coast:block:salt_brick',
    properties: { facing: 'east', finish: 'polished' },
  })
  expect([...packs]).toEqual([world.lock.packages[0].digest])
  await page.goto('./')
  await enter(page, 'coast')
  await expect(page.locator('.hotbar strong')).toHaveText('海盐砖')
  await page.keyboard.press('e')
  await expect(page.locator('.backpack .cell').first()).toHaveAccessibleName(/海盐砖 × 2/)
  await page.keyboard.press('Escape')
  await leave(page)
  await create(page, 'default')
  await page.keyboard.press('e')
  await expect(page.locator('.kiln,.chest')).toHaveCount(0)
  await expect(page.locator('.choices')).not.toContainText('海盐砖')
  await expect(page.locator('[data-panel^="coast:"]')).toHaveCount(0)
})

test('shoal gathers with a tiered chisel, crafts and restores wear', async ({ page }) => {
  await page.goto('./?profile=shoal')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill('shoal')
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).click()
  await waitForWorld(page)
  const canvas = page.locator('canvas')
  await expect(page.locator('.vitals .health')).toContainText('生命')
  await expect(page.locator('.vitals .hunger')).toHaveCount(0)
  await canvas.click()
  await page.mouse.down()
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.mouse.up()
  await page.keyboard.press('e')
  const bag = page.locator('.backpack .cell')
  await expect(bag.first()).toHaveAccessibleName(/潮凿.*7/)
  await expect(bag.nth(1)).toHaveAccessibleName(/盐晶 × 3/)
  await bag.nth(1).click()
  await page.locator('.grid .cell').first().click()
  await page.locator('.craft').click()
  await page.keyboard.press('Escape')
  await leave(page)
  await enter(page, 'shoal')
  await page.keyboard.press('e')
  await expect(bag.first()).toHaveAccessibleName(/潮凿.*7/)
  await expect(bag.nth(1)).toHaveAccessibleName(/海盐砖 × 1/)
  await bag.first().click()
  await page.locator('.equip').click()
  await page.keyboard.press('Escape')
  await expect(page.locator('.air')).toContainText('12 / 12')
  await page.keyboard.press('e')
  await page.locator('.unequip').click()
  await expect(bag.first()).toHaveAccessibleName(/潮凿.*7/)
})

test('world sound layers feed real placement and close on leave', async ({ page }) => {
  await page.addInitScript(() => {
    const create = globalThis.AudioContext.prototype.createBiquadFilter
    globalThis.filters = []
    globalThis.AudioContext.prototype.createBiquadFilter = function () {
      const f = create.call(this)
      globalThis.filters.push(f)
      return f
    }
  })
  for (const [profile, hz] of [
    ['coast', 2800],
    ['bay', 1750],
    ['default', 920],
  ]) {
    await create(page, profile)
    await page.locator('canvas').click()
    await page.mouse.click(720, 470, { button: 'right' })
    await expect(page.locator('canvas')).toHaveAttribute('data-edits', '1')
    expect(await page.evaluate(() => globalThis.filters.map((f) => f.frequency.value))).toContain(
      hz,
    )
    await page.keyboard.press('Escape')
    await leave(page)
    await expect
      .poll(() =>
        page.evaluate(() => globalThis.filters.every((f) => f.context.state === 'closed')),
      )
      .toBe(true)
  }
})

test('local action grants reject conflicts, rebind mouse, keyboard and pad and revoke', async ({
  page,
}) => {
  await page.addInitScript(() =>
    Object.defineProperty(navigator, 'getGamepads', {
      value: () => [
        {
          index: 0,
          id: 'Nintendo Switch Pro Controller',
          connected: true,
          mapping: 'standard',
          axes: [0, 0, 0, 0],
          buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === globalThis.button })),
        },
      ],
    }),
  )
  await create(page, 'coast')
  const open = async () => {
    await page.keyboard.press('Escape')
    await page.getByRole('button', { name: '设置', exact: true }).click()
    await page.getByText('键鼠与手柄').click()
  }
  const key = page.getByLabel('海岸背包 · 键鼠')
  const pad = page.getByLabel('海岸背包 · 手柄')
  const done = page.getByRole('button', { name: '完成', exact: true })
  const resume = async () => {
    await done.click()
    await done.click()
    await page.keyboard.press('Escape')
  }
  const inventory = page.locator('.inventory')
  await open()
  await key.selectOption('KeyW')
  await expect(page.getByRole('alert')).toContainText('冲突')
  await key.selectOption('KeyK')
  await pad.selectOption('11')
  await expect(page.getByRole('alert')).toContainText('冲突')
  await pad.selectOption('8')
  await expect(pad.locator('..').locator('kbd')).toHaveText('−')
  await resume()
  await page.keyboard.press('k')
  await expect(inventory).toBeVisible()
  await page.keyboard.press('Escape')
  await page.evaluate(() => (globalThis.button = 8))
  await expect(inventory).toBeVisible()
  await page.evaluate(() => (globalThis.button = -1))
  await page.keyboard.press('Escape')
  await open()
  await key.selectOption('Mouse1')
  await pad.selectOption('')
  await resume()
  await page.locator('canvas').click()
  await page.mouse.click(720, 470, { button: 'middle' })
  await expect(inventory).toBeVisible()
  await page.keyboard.press('Escape')
  await open()
  await key.selectOption('')
  await resume()
  await page.keyboard.press('k')
  await page.evaluate(() => (globalThis.button = 8))
  await page.waitForTimeout(250)
  await expect(inventory).toHaveCount(0)
  await page.keyboard.press('Escape')
  await leave(page)
  await create(page, 'bay')
  await open()
  await expect(key).toHaveCount(0)
  await expect(page.getByLabel('潮湾背包 · 键鼠')).toHaveValue('')
})

for (const profile of ['dune', 'duneReverse', 'mist', 'mistReverse']) {
  test('offline extension edit and reopen · ' + profile, async ({ page }) => {
    test.skip(process.env.CV_OFFLINE !== '1', 'Offline package suite')
    await page.goto('./?profile=' + profile)
    await openWorldList(page)
    await page.getByText('新建世界').click()
    await page.getByLabel('世界名称').fill(profile)
    await page.getByLabel('种子').fill(profile.startsWith('mist') ? '8' : '42')
    if (profile.startsWith('mist')) await page.getByLabel('模式').selectOption('survival')
    await page.getByText('创建', { exact: true }).click()
    await waitForWorld(page)
    const canvas = page.locator('canvas')
    if (profile.startsWith('dune')) {
      const host = await page.evaluateHandle(offlineShoal, { dune: profile })
      const event = await host.evaluate((h) => JSON.parse(h.request(2, 0)))
      expect(event.target.id).toBe('dune:block:ripple')
      await expect(canvas).toHaveAttribute(
        'data-target',
        [...event.position, ...event.face].join(','),
      )
    }
    await canvas.click()
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', /^[1-9]/)
    await page.mouse.up()
    const target = await canvas.getAttribute('data-target')
    if (profile.startsWith('mist')) {
      await page.keyboard.press('e')
      await moveOne(page, 0, 0)
      await expect(page.locator('.craft')).toHaveText('合成 雾盐片 × 4')
      await page.locator('.craft').click()
      await page.keyboard.press('Escape')
    }
    await page.keyboard.press('Escape')
    await leave(page)
    const world = await saved(page, profile)
    expect(world.lock.packages.map((p) => p.id).sort()).toEqual(
      profile.startsWith('mist') ? ['craftverse', 'mist'] : ['dune', 'shoal'],
    )
    await enter(page, profile)
    await expect(canvas).toHaveAttribute('data-target', target)
    if (profile.startsWith('mist')) {
      await page.keyboard.press('e')
      await expect(page.locator('.backpack .cell').first()).toHaveAccessibleName(/雾盐片 × 4/)
    }
  })
}

test.describe('offline shoal', () => {
  test.skip(process.env.CV_OFFLINE !== '1', 'Offline package suite')
  test.beforeEach(async ({ page }) => {
    await create(page, 'shoal')
    await page.keyboard.press('Escape')
    expect(await page.evaluate(() => navigator.onLine)).toBe(false)
  })

  test('dimension and character mode survive a cold reload', async ({ page }) => {
    await page.locator('.resume').click()
    const command = await pauseHost(page)
    const mode = page.getByLabel('角色模式')
    expect((await command('atlas')).instance).toBe('shoal:world:inlet')
    expect(await command({ travel: 'shoal:world:clouds', entry: false })).toBe('ok')
    expect((await command('atlas')).instance).toBe('shoal:world:clouds')
    await page.locator('.world-settings').click()
    await expect(page.locator('.game-dialog')).not.toContainText(/潮汐湾|云海/)
    await mode.selectOption('adventure')
    await page.keyboard.press('Escape')
    await leave(page)
    await page.reload()
    await enter(page, 'shoal')
    const reopened = await pauseHost(page)
    await page.locator('.world-settings').click()
    await expect(mode).toHaveValue('adventure')
    await mode.selectOption('base')
    expect((await reopened('atlas')).instance).toBe('shoal:world:clouds')
    expect(await reopened({ travel: 'shoal:world:inlet', entry: false })).toBe('ok')
    expect((await reopened('atlas')).instance).toBe('shoal:world:inlet')
  })

  test('irrigation, crop age and spreading fire resume after a checkpoint', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.edit(1, 0)
      h.edit(1, 0, 'bucket', -1.01)
      h.edit(2, 0, 'carrots_seeds')
      h.step(180)
      const young = h.target(2, 0)
      h.reopen()
      h.step(180)
      const ripe = h.target(2, 0)
      h.edit(-2, 0, 'salt_brick')
      const ignited = h.sim.burning.length
      h.step(60)
      return {
        young,
        ripe,
        volume: h.sim.water.map((w) => w[1]),
        ignited,
        burning: h.sim.burning.length,
      }
    })
    expect(result).toEqual({
      young: { id: 'shoal:block:carrots', properties: { age: '1' } },
      ripe: { id: 'shoal:block:carrots', properties: { age: '2' } },
      volume: [8],
      ignited: 1,
      burning: 5,
    })
  })

  test('fluid disperses without duplication, and rest advances only the sky', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.edit(2, 0, 'bucket')
      h.step(24)
      const volumes = h.sim.water.map((w) => w[1]).sort()
      const day = h.command('rest')
      h.step(900)
      h.reopen()
      const night = JSON.parse(h.command('climate'))
      const total = h.sim.water.reduce((n, w) => n + w[1], 0)
      const rest = h.command('rest')
      const morning = JSON.parse(h.command('climate'))
      return { volumes, day, night, total, rest, morning, tick: h.sim.tick }
    })
    expect(result).toMatchObject({
      volumes: [1, 1, 1, 1, 4],
      day: 'rejected',
      night: { night: true, rain: true },
      total: 8,
      rest: 'ok',
      morning: { night: false, phase: 0 },
      tick: 924,
    })
  })

  test('natural spawn, taming, breeding and trade enforce ownership and cooldown', async ({
    page,
  }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.supplies()
      h.step(120)
      h.step(22, -Math.PI / 2, 80)
      const before = h.act('trade', 0, -3)
      const tame = h.act('tame', 0, -3, 2)
      const early = h.act('trade', 0, -3)
      h.step(180)
      const count = h.sim.mobs.length
      const breed = h.act('breed', 0, -3, 2)
      const offspring = h.sim.mobs.length - count
      h.step(180)
      const trade = h.act('trade', 0, -3)
      h.reopen()
      const again = h.act('trade', 0, -3)
      return {
        before,
        tame,
        early,
        breed,
        offspring,
        trade,
        again,
        mob: h.sim.mobs[0],
        items: h.inventory.items.backpack,
      }
    })
    expect(result).toMatchObject({
      before: 'rejected',
      tame: 'ok',
      early: 'rejected',
      breed: 'ok',
      offspring: 1,
      trade: 'ok',
      again: 'rejected',
      mob: { kind: 'shoal:entity:limpet', stock: 3, owner: 'player/observer' },
    })
    expect(result.items).toContainEqual({ item: 'shoal:item:salt_brick', count: 1 })
  })

  test('projectiles, melee and trial victory persist without duplicate loot', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.supplies()
      h.step(1)
      const trial = h.act('trial', 0, -2, 2, -0.01)
      const shot = h.act('shoot', 0, -2)
      const cooldown = h.act('strike', 0, -2)
      h.step(24)
      const guard = h.sim.mobs[0]
      const strikes = [h.act('strike', 0, -2)]
      h.step(24)
      // One tick into the stride, the guard has not reached the next cell yet.
      const premature = h.act('strike', 0, -1)
      h.reopen()
      strikes.push(h.act('strike', 0, -2))
      h.step(24)
      strikes.push(h.act('strike', 0, -1))
      h.step(24)
      h.reopen()
      const retry = h.act('trial', 0, -2, 2, -0.01)
      const drops = h.inventory.items.workshop.ground.map((d) => d.stack)
      return { trial, shot, cooldown, guard, premature, strikes, won: h.sim.won, retry, drops }
    })
    expect(result).toMatchObject({
      trial: 'ok',
      shot: 'ok',
      cooldown: 'rejected',
      guard: { kind: 'shoal:entity:reef_guard', hp: 8 },
      premature: 'rejected',
      strikes: ['ok', 'ok', 'ok'],
      won: true,
      retry: 'rejected',
      drops: [{ item: 'shoal:item:salt_brick', count: 4 }],
    })
  })

  test('button pulse drives a two-part door and lamp until expiry', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      // Face the opening head-on. A diagonal ray can hit the folded panel.
      h.edit(0, 2, 'sluice')
      h.edit(1, 2, 'strand')
      h.edit(2, 2, 'key')
      h.edit(2, 1, 'strand')
      h.edit(2, 0, 'beacon')
      const pulse = h.act('use', 2, 2)
      h.step(2)
      h.reopen()
      const levels = h.sim.ports.map((p) => p.level)
      const lit = h.target(2, 0).properties.lit
      const through = JSON.parse(h.request(0, 2, null, 0.1)).target.id
      h.step(90)
      return {
        pulse,
        levels,
        lit,
        through,
        closed: h.target(0, 2),
        off: h.target(2, 0).properties.lit,
      }
    })
    expect(result).toMatchObject({
      pulse: 'ok',
      levels: [14, 0, 14, 15, 14, 14],
      lit: 'true',
      through: 'shoal:block:crust',
      closed: {
        id: 'shoal:block:sluice',
        properties: { half: 'lower', open: 'false', powered: 'false' },
      },
      off: 'false',
    })
  })

  test('relay and inverter resume a delayed switch edge', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      const line = ['latch', 'delay', 'inverse', 'beacon']
      line.forEach((item, i) => h.edit(i - 2, 2, item))
      h.step(12)
      const press = h.act('use', -2, 2)
      h.step(1)
      h.reopen()
      const edge = h.sim.ports[1].pending
      h.step(5)
      const before = h.sim.ports.map((p) => p.level)
      h.step(7)
      const after = h.sim.ports.map((p) => p.level)
      return { press, edge, before, after }
    })
    expect(result).toEqual({
      press: 'ok',
      edge: [6, true],
      before: [15, 0, 15, 15],
      after: [15, 15, 0, 0],
    })
  })

  test('a five-block line resumes in transit and presses exactly two salt into one brick', async ({
    page,
  }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.supplies()
      const line = ['crate', 'duct', 'compactor', 'duct', 'crate']
      line.forEach((item, index) => h.edit(index - 2, 2, item))
      const inserts = [h.act('insert', -2, 2), h.act('insert', -2, 2)]
      h.step(16)
      h.reopen()
      const transit = h.sim.ports[1].cargo[0]
      h.step(80)
      const extracts = [h.act('extract', 2, 2), h.act('extract', 2, 2)]
      return { inserts, transit, extracts, items: h.inventory.items.backpack.slice(1, 4) }
    })
    expect(result).toEqual({
      inserts: ['ok', 'ok'],
      transit: { item: 'shoal:item:salt', count: 1 },
      extracts: ['ok', 'rejected'],
      items: [
        { item: 'shoal:item:salt', count: 4 },
        { item: 'shoal:item:carrots', count: 8 },
        { item: 'shoal:item:salt_brick', count: 1 },
      ],
    })
  })

  test('mode changes revoke pending edits and spectator freezes the clock', async ({ page }) => {
    const host = await page.evaluateHandle(offlineShoal)
    const result = await host.evaluate((h) => {
      h.step(1)
      const pin = h.command('pin')
      const pending = h.request(1, 0, 'key')
      const adventure = h.command({ mode: 'adventure' })
      const stale = h.commit(pending)
      const dig = !!h.request(1, 0)
      h.edit(1, 0, 'key')
      const observer = h.command({ mode: 'spectator' })
      const place = !!h.request(0, 1, 'key')
      const use = h.act('use', 1, 0)
      h.step(120)
      const tick = h.sim.tick
      h.reopen()
      const marks = JSON.parse(h.command('atlas')).marks.length
      const denied = h.command('pin')
      const base = h.command({ mode: 'base' })
      const allowed = h.act('use', 1, 0)
      return {
        pin,
        adventure,
        stale,
        dig,
        observer,
        place,
        use,
        tick,
        marks,
        denied,
        base,
        allowed,
      }
    })
    expect(result).toEqual({
      pin: 'ok',
      adventure: 'ok',
      stale: 'stale',
      dig: false,
      observer: 'ok',
      place: false,
      use: 'rejected',
      tick: 1,
      marks: 1,
      denied: 'rejected',
      base: 'ok',
      allowed: 'ok',
    })
  })

  for (const hardcore of [false, true]) {
    test('survival death and respawn · ' + (hardcore ? 'hardcore' : 'base'), async ({ page }) => {
      const host = await page.evaluateHandle(offlineShoal, { creative: false })
      const result = await host.evaluate((h, hardcore) => {
        h.supplies()
        h.step(1)
        const mode = h.command({ mode: hardcore ? 'hardcore' : 'base' })
        const change = h.command({ mode: 'base' })
        const trial = h.act('trial', 0, -2, 2, -0.01)
        h.step(600)
        h.reopen()
        const before = h.inventory.vitals.health[0]
        const respawn = h.command('respawn')
        return { mode, change, trial, before, respawn, after: h.inventory.vitals.health[0] }
      }, hardcore)
      expect(result).toEqual({
        mode: 'ok',
        change: hardcore ? 'rejected' : 'ok',
        trial: 'ok',
        before: 0,
        respawn: hardcore ? 'rejected' : 'ok',
        after: hardcore ? 0 : 20,
      })
    })
  }
})
