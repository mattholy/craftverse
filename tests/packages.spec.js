import { test, expect } from '@playwright/test'
import { simulateLock, openWorldList, selectWorld } from './play-helpers.js'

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
  await resume()
  await page.keyboard.press('k')
  await expect(inventory).toBeVisible()
  await page.keyboard.press('Escape')
  await page.evaluate(() => (globalThis.button = 11))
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
  await page.evaluate(() => (globalThis.button = 11))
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
    await page.getByLabel('种子').fill('42')
    if (profile.startsWith('mist')) await page.getByLabel('模式').selectOption('survival')
    await page.getByText('创建', { exact: true }).click()
    await waitForWorld(page)
    const canvas = page.locator('canvas')
    await canvas.click()
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', /^[1-9]/)
    await page.mouse.up()
    const target = await canvas.getAttribute('data-target')
    await page.keyboard.press('Escape')
    await leave(page)
    const world = await saved(page, profile)
    expect(world.lock.packages.map((p) => p.id).sort()).toEqual(
      profile.startsWith('mist') ? ['craftverse', 'mist'] : ['dune', 'shoal'],
    )
    await enter(page, profile)
    await expect(canvas).toHaveAttribute('data-target', target)
  })
}
