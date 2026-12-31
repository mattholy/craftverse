import { test, expect } from '@playwright/test'
import { simulateLock } from './play-helpers.js'

test.skip(!process.env.CV_GAME_CONFIG, 'Requires the host profiles from tests/fixtures/games.json')
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
test.beforeEach(async ({ page }) => {
  await simulateLock(page)
  await page.setViewportSize({ width: 1440, height: 940 })
})

async function enter(page, name, invalid = false) {
  await page.locator('li').filter({ hasText: name }).getByText('进入').click()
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
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(profile)
  await page.getByLabel('种子').fill('42')
  await page.getByText('创建', { exact: true }).click()
  await enter(page, profile, invalid)
}
async function leave(page) {
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.getByText('新建世界')).toBeVisible()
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
        player: await read('player/local'),
        region: await read(Object.keys(records).find((k) => k.startsWith('surface/'))),
      }
    }
    throw new Error(name)
  }, name)
}
async function moveOne(page, from, to, group = 'grid') {
  await page.locator('.backpack .cell').nth(from).click({ button: 'right' })
  await page
    .locator('.' + group + ' .cell')
    .nth(to)
    .click()
}
async function place(page, id, label, rgb) {
  await page.getByRole('textbox').fill(id)
  const choice = page.locator('.choices button')
  await expect(choice).toHaveText(label)
  await expect(choice.locator('i')).toHaveCSS('color', rgb)
  await choice.click()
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
    await expect.poll(x).toBeGreaterThan(wall - 0.4)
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
    await page.locator('.recipes').click()
    await expect(page.locator('.tools')).toContainText('潮光砖')
    await moveOne(page, 1, 0)
    await expect(page.locator('.craft')).toBeDisabled()
    await moveOne(page, 2, 1)
    await expect(page.locator('.craft')).toHaveText('合成 潮光砖 × 1')
    await page.locator('.craft').click()
    await expect(page.locator('.backpack .cell').nth(7)).toHaveAccessibleName(/潮光砖 × 1/)
    await place(page, 'bay:brick', '潮光砖', 'rgb(65, 222, 209)')
    const world = await saved(page, profile)
    expect(world.region[1][0][1]).toEqual({
      id: 'bay:brick',
      properties: { facing: 'east', finish: 'polished' },
    })
    expect(world.player.slots[0]).toBe('bay:brick')
    expect(world.player.backpack.slice(1, 3).map((s) => s.count)).toEqual([7, 7])
    await create(page, 'missing', true)
    await leave(page)
    await page.goto('./')
    await enter(page, profile)
    await expect(page.locator('.hotbar strong')).toHaveText('潮光砖')
    await page.keyboard.press('e')
    await expect(page.locator('.backpack .cell').nth(7)).toHaveAccessibleName(/潮光砖 × 1/)
    await page.keyboard.press('Escape')
    await leave(page)
    expect(await saved(page, profile)).toEqual(world)
  })
