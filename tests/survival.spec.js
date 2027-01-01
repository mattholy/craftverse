import { expect, test } from '@playwright/test'
import { checkBlockPanels, simulatePanelPad } from './block-panels.js'
import { simulateLock, openWorldList, selectWorld } from './play-helpers.js'
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : undefined,
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
const look = (page, movementY) =>
  page.evaluate(
    (movementY) => globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementY })),
    movementY,
  )

test('survival gathering, tool wear, food and shelter persist without instructional panels', async ({
  page,
}) => {
  test.setTimeout(150000)
  await simulateLock(page)
  await page.setViewportSize({ width: 1440, height: 940 })
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).click()
  async function waitForWorld() {
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
  }
  await waitForWorld()
  const canvas = page.locator('canvas')
  const bag = page.locator('.backpack .cell')
  const grid = page.locator('.grid .cell')
  const bar = page.locator('.hands')
  await expect(bar.locator('b')).toHaveCount(0)
  await expect(page.locator('.route')).toHaveCount(0)
  const mine = async (n) => {
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', String(n), { timeout: 15000 })
    await page.mouse.up()
  }
  const height = () => canvas.evaluate((el) => Number(el.dataset.eye.split(',')[1]))
  const start = await height()
  await canvas.click()
  await mine(1)
  await page.keyboard.press('e')
  await expect(page.locator('.route, .backpack details')).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/草方块 × 1/)
  await expect(bag.nth(1)).toHaveAccessibleName(/云根球 × 1/)
  for (const i of [0, 1]) {
    await bag.nth(i).click()
    await grid.nth(i).click()
  }
  await page.locator('.craft').click()
  await expect(bag.first()).toHaveAccessibleName(/云根铲.*24/)
  await page.keyboard.press('Escape')
  await canvas.click()
  await look(page, 600)
  await expect(canvas).toHaveAttribute('data-view', /,-1.56/)
  for (let n = 2; n <= 4; n++) {
    await mine(n)
    await expect.poll(height, { timeout: 15000 }).toBeCloseTo(start - n + 1, 2)
  }
  await expect(page.locator('.vitals')).toContainText('已领取成长奖励')
  await page.keyboard.press('e')
  await expect(bag.first()).toHaveAccessibleName(/云根铲.*21/)
  await page.locator('.backpack .cell').filter({ hasText: '云根球' }).click()
  await page.locator('.eat').click()
  await expect(page.locator('.notice')).toContainText('物品已保留')
  await expect(page.locator('.dispel,.stamina')).toHaveCount(0)
  const lamp = bag.filter({ hasText: '荧石' })
  await expect(lamp).toHaveAccessibleName(/荧石 × 1/)
  const slot = JSON.parse(await lamp.getAttribute('data-slot'))[1]
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press(String(slot + 1))
  await expect(bar.locator('strong')).toHaveText('荧石')
  await look(page, -1024)
  await expect(canvas).toHaveAttribute('data-target', /,-1,0,0$/)
  await page.mouse.click(720, 470, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '5')
  await expect(bar.locator('strong')).toHaveText('空手')
  await expect(canvas).toHaveAttribute('data-target', /,0,-1,0$/)
  const roof = await canvas.getAttribute('data-target')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.getByText('单人游戏')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await waitForWorld()
  await expect(canvas).toHaveAttribute('data-target', roof)
  await expect.poll(height, { timeout: 15000 }).toBeCloseTo(start - 3, 2)
  await expect(page.locator('.vitals')).toContainText('已领取成长奖励')
  await page.keyboard.press('e')
  await expect(lamp).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/云根铲.*21/)
  await expect(page.locator('.dispel,.stamina')).toHaveCount(0)
})

async function gatherAboveTable(page, canvas, x, y, z) {
  // Both tree routes have two more reachable logs above the placed table.
  await look(page, -632)
  for (const [i, face] of ['-1,0,0', '0,-1,0'].entries()) {
    await expect(canvas).toHaveAttribute('data-target', [x, y + i + 1, z, face].join(','))
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', String(i + 3), { timeout: 50000 })
    await page.mouse.up()
    await expect(page.locator('.hands span[aria-current=true] b')).toHaveText(String(i + 1), {
      timeout: 10000,
    })
  }
  await look(page, 632)
  await expect(canvas).toHaveAttribute('data-target', [x, y, z, -1, 0, 0].join(','))
  await page.mouse.click(640, 400, { button: 'right' })
}

async function craftChest(page, panel, pad) {
  const grid = panel.locator('[data-panel-group="workspace"]')
  const cells = grid.locator('.slot')
  const first = panel.locator('[data-panel-group="bar"] .slot').first()
  const occupied = panel
    .locator('[data-panel-group="bag"], [data-panel-group="bar"]')
    .locator('.slot:not([title="空格"])')
  const cursor = panel.locator('.table-cursor')
  const take = panel.locator('.output button')
  const shift = { modifiers: ['Shift'] }

  // Leave one log on the cursor and one in the ninth cell. Both must come back once.
  await expect(first).toHaveAttribute('title', '云杉原木 × 2')
  await first.hover()
  await first.press('1')
  await expect(first).toHaveAttribute('title', '云杉原木 × 2')
  await first.click()
  await cells.nth(8).click({ button: 'right' })
  await expect(occupied).toHaveCount(0)
  await expect(cursor).toHaveAttribute('title', '云杉原木 × 1')
  await expect(cells.nth(8)).toHaveAttribute('title', '云杉原木 × 1')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
  await page.keyboard.press('r')
  await expect(grid.getByTitle('空格')).toHaveCount(9)
  await expect(cursor).toHaveCount(0)
  await expect(take).toBeDisabled()
  await expect(occupied).toHaveCount(1)
  await expect(first).toHaveAttribute('title', '云杉原木 × 2')

  // The same focus targets work with a standard controller, including
  // half-stack pickup, directional navigation and quick transfer.
  await first.focus()
  await pad(2)
  await expect(cursor).toHaveAttribute('title', '云杉原木 × 1')
  await cells.nth(7).focus()
  await pad(15)
  await expect(cells.nth(8)).toBeFocused()
  await pad(0)
  await expect(cursor).toHaveCount(0)
  await expect(cells.nth(8)).toHaveAttribute('title', '云杉原木 × 1')
  await pad(3)
  await expect(grid.getByTitle('空格')).toHaveCount(9)
  await expect(first).toHaveAttribute('title', '云杉原木 × 2')

  // The book places one real input. Stack the other log by hand and take both batches.
  await panel.locator('.recipe-toggle').click()
  const search = panel.locator('.recipe-book input[type=search]')
  const results = panel.locator('.recipe-book .results')
  await search.fill('云杉木板')
  await results.getByRole('button', { name: '云杉木板', exact: true }).click()
  await expect(take).toHaveAccessibleName('合成 云杉木板 × 4')
  await expect(first).toHaveAttribute('title', '云杉原木 × 1')
  await first.click()
  await grid.getByTitle('云杉原木 × 1').click()
  await expect(grid.getByTitle('云杉原木 × 2')).toHaveCount(1)
  await expect(occupied).toHaveCount(0)
  await take.click(shift)
  await expect(cursor).toHaveCount(0)
  await expect(occupied).toHaveCount(1)
  await expect(first).toHaveAttribute('title', '云杉木板 × 8')
  await expect(take).toBeDisabled()

  // Trace the rim, remove one corner and let the recipe book reuse the other seven.
  await first.click()
  await cells.first().hover()
  await page.mouse.down({ button: 'right' })
  for (const i of [1, 2, 5, 8, 7, 6, 3]) await cells.nth(i).hover()
  await page.mouse.up({ button: 'right' })
  await expect(cursor).toHaveCount(0)
  await expect(grid.getByTitle('云杉木板 × 1')).toHaveCount(8)
  await expect(cells.nth(4)).toHaveAttribute('title', '空格')
  await expect(take).toHaveAccessibleName('合成 箱子 × 1')
  await cells.nth(8).click(shift)
  await expect(take).toBeDisabled()
  await expect(grid.getByTitle('云杉木板 × 1')).toHaveCount(7)
  await expect(occupied).toHaveAttribute('title', '云杉木板 × 1')
  await search.fill('箱子')
  await results.getByRole('button', { name: '箱子', exact: true }).click()
  await expect(grid.getByTitle('云杉木板 × 1')).toHaveCount(8)
  await expect(grid.locator('.slot.ghost')).toHaveCount(0)
  await expect(cells.nth(4)).toHaveAttribute('title', '空格')
  await expect(occupied).toHaveCount(0)
  await expect(take).toHaveAccessibleName('合成 箱子 × 1')
  await take.click()
  await expect(cursor).toHaveAttribute('title', '箱子 × 1')
  await expect(occupied).toHaveCount(0)
  await first.click()
  await expect(cursor).toHaveCount(0)
  await results.getByRole('button', { name: /箱子.*不足/ }).click()
  await expect(take).toBeDisabled()
  await expect(grid.locator('.slot.ghost')).toHaveCount(8)
  await expect(occupied).toHaveAttribute('title', '箱子 × 1')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
}

async function useChest(page, canvas, target, reopen, pad) {
  // Replace the workbench on the stump with the chest crafted from the two logs above it.
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('2')
  await expect(page.locator('.hands strong')).toHaveText('箱子')
  const use = () => page.mouse.click(640, 400, { button: 'right' })
  await use()
  await expect(canvas).toHaveAttribute('data-edits', '2')
  await expect(canvas).toHaveAttribute('data-target', target)
  await use()
  const panel = page.locator('[data-block-panel="storage"]')
  const slots = panel.locator('[data-panel-group="workspace"] button.slot')
  const backpack = panel.locator('[data-panel-group="bag"], [data-panel-group="bar"]')
  const table = backpack.getByTitle('工作台 × 1')
  const cursor = panel.locator('.table-cursor')
  const shift = { modifiers: ['Shift'] }
  await expect(slots).toHaveCount(27)
  await expect(panel.locator('.recipe-toggle, .output')).toHaveCount(0)
  await table.click(shift)
  await expect(table).toHaveCount(0)
  await expect(slots.first()).toHaveAttribute('title', '工作台 × 1')
  await slots.first().focus()
  await pad(0)
  await expect(cursor).toHaveAttribute('title', '工作台 × 1')
  await slots.nth(25).focus()
  await pad(15)
  await expect(slots.last()).toBeFocused()
  await page.keyboard.press('Enter')
  await expect(cursor).toHaveCount(0)
  await expect(slots.last()).toHaveAttribute('title', '工作台 × 1')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
  await expect(page.locator('.hands b')).toHaveCount(0)

  await reopen()
  await expect(canvas).toHaveAttribute('data-target', target)
  await canvas.click()
  await use()
  await expect(slots.nth(26)).toHaveAttribute('title', '工作台 × 1')
  await expect(panel.getByTitle('空格')).toHaveCount(62)
  await slots.last().click(shift)
  await expect(table).toHaveCount(1)
  await expect(slots.last()).toHaveAttribute('title', '空格')

  // Breaking the filled chest returns the contents and the container exactly once.
  await table.click(shift)
  await expect(slots.first()).toHaveAttribute('title', '工作台 × 1')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
  await canvas.click()
  await page.mouse.down()
  await expect(canvas).toHaveAttribute('data-edits', '1', { timeout: 50000 })
  await page.mouse.up()
  await expect(page.locator('.hands b')).toHaveCount(2, { timeout: 10000 })
  await page.keyboard.press('e')
  const bag = page.locator('.backpack')
  await expect(bag.getByTitle('工作台 × 1')).toHaveCount(1)
  await expect(bag.getByTitle('箱子 × 1')).toHaveCount(1)
  await expect(bag.locator('.cell:not([title="空格"])')).toHaveCount(2)
}

async function craftWoodenPickaxe(page, panel) {
  const grid = panel.locator('[data-panel-group="workspace"] .slot')
  const bar = panel.locator('[data-panel-group="bar"] .slot')
  const take = panel.locator('.output button')
  const shift = { modifiers: ['Shift'] }
  await expect(bar.first()).toHaveAttribute('title', '橡木原木 × 2')
  await bar.first().click()
  await grid.first().click()
  await expect(take).toHaveAccessibleName('合成 橡木木板 × 4')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 8')

  await panel.locator('.recipe-toggle').click()
  const search = panel.locator('.recipe-book input[type=search]')
  const results = panel.locator('.recipe-book .results')
  await search.fill('木棍')
  await results.getByRole('button', { name: '木棍', exact: true }).click()
  await expect(take).toHaveAccessibleName('合成 木棍 × 4')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 6')
  await expect(bar.nth(1)).toHaveAttribute('title', '木棍 × 4')

  await search.fill('木镐')
  await results.getByRole('button', { name: '木镐', exact: true }).click()
  for (const i of [0, 1, 2]) await expect(grid.nth(i)).toHaveAttribute('title', '橡木木板 × 1')
  for (const i of [4, 7]) await expect(grid.nth(i)).toHaveAttribute('title', '木棍 × 1')
  await expect(take).toHaveAccessibleName('合成 木镐 × 1，耐久 59')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 3')
  await expect(bar.nth(1)).toHaveAttribute('title', '木棍 × 2')
  await expect(bar.nth(2)).toHaveAttribute('title', '木镐 × 1，耐久 59')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
}

async function mineFirstStone(page, canvas, held) {
  // Seed 8522 has one grass block and three dirt blocks above the first stone.
  await canvas.click()
  await page.keyboard.press('9')
  await expect(held).toHaveText('空手')
  await look(page, 600)
  await expect(canvas).toHaveAttribute('data-target', '-1765,32,-1016,0,1,0')
  const dig = async (n) => {
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', String(n), { timeout: 30000 })
    await page.mouse.up()
  }
  for (let n = 5; n <= 8; n++) await dig(n)
  await expect(canvas).toHaveAttribute('data-target', '-1765,28,-1016,0,1,0')

  await page.keyboard.press('3')
  await expect(held).toHaveText('木镐')
  const wear = page.locator('.hands span[aria-current=true] b')
  await expect(wear).toHaveText('59')
  const stacks = page.locator('.hands span b')
  const before = await stacks.count()
  await dig(9)
  await expect(wear).toHaveText('58')
  await expect(stacks).toHaveCount(before + 1, { timeout: 10000 })
  await expect(canvas).toHaveAttribute('data-target', '-1765,27,-1016,0,1,0')
}

test.describe('survival wood', () => {
  // Keep the same CSS layout while reducing raster work on software WebGPU.
  test.use({ deviceScaleFactor: process.env.CV_EDGE ? 1 : 0.5 })
  for (const [seed, x, y, z, species] of [
    ['785', -2023, 117, -1016, '云杉'],
    ['8522', -1764, 34, -1016, '橡木'],
  ]) {
    test(`from spawn to a placed workbench, seed ${seed}`, async ({ page }) => {
      const makeChest = seed === '785'
      const pad = makeChest && (await simulatePanelPad(page))
      test.setTimeout(400000)
      await simulateLock(page)
      await page.setViewportSize({ width: 1280, height: 800 })
      await page.goto('./')
      await openWorldList(page)
      await page.getByText('新建世界').click()
      await page.getByLabel('种子').fill(seed)
      await page.getByLabel('模式').selectOption('survival')
      await page.getByText('创建', { exact: true }).click()
      const playing = () =>
        expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
          timeout: 20000,
        })
      const reopen = async () => {
        await page.keyboard.press('Escape')
        await page.getByRole('button', { name: /返回主菜单/ }).click()
        await expect(page.getByText('单人游戏')).toBeVisible()
        await page.reload()
        await selectWorld(page)
        await page.getByRole('button', { name: '进入' }).click()
        await playing()
      }
      await playing()
      const canvas = page.locator('canvas')
      const held = page.locator('.hands strong')
      const target = [x, y, z, -1, 0, 0].join(',')
      await expect(held).toHaveText('空手')
      await canvas.click()
      await page.keyboard.down('w')
      await expect
        .poll(() => canvas.evaluate((el) => Number(el.dataset.eye.split(',')[0])), {
          timeout: 75000,
        })
        .toBeGreaterThan(x - 0.33)
      await page.keyboard.up('w')
      await expect(canvas).toHaveAttribute('data-target', target)
      await page.mouse.down()
      await expect(canvas).toHaveAttribute('data-edits', '1', { timeout: 50000 })
      await page.mouse.up()
      await expect(held).toHaveText(`${species}原木`, { timeout: 10000 })
      await page.keyboard.press('e')
      const bag = page.locator('.backpack .cell')
      const grid = page.locator('.grid .cell')
      const craft = page.locator('.craft')
      await expect(bag.first()).toHaveAccessibleName(new RegExp(`${species}原木 × 1`))
      await bag.first().click()
      await grid.first().click()
      await expect(craft).toHaveAccessibleName(`合成 ${species}木板 × 4`)
      await craft.click()
      await expect(bag.first()).toHaveAccessibleName(new RegExp(`${species}木板 × 4`))
      await bag.first().click()
      for (const i of [1, 3]) await grid.nth(i).click({ button: 'right' })
      await expect(craft).toHaveAccessibleName('合成 木棍 × 4')
      for (const i of [0, 2]) await grid.nth(i).click({ button: 'right' })
      await expect(craft).toHaveAccessibleName('合成 工作台 × 1')
      await craft.click()
      await expect(bag.first()).toHaveAccessibleName(/工作台 × 1/)
      await page.keyboard.press('Escape')
      await canvas.click()
      await page.mouse.click(640, 400, { button: 'right' })
      await expect(canvas).toHaveAttribute('data-edits', '2')
      await expect(held).toHaveText('空手')
      await expect(canvas).toHaveAttribute('data-target', target)
      await page.mouse.click(640, 400, { button: 'right' })
      const panel = page.locator('[data-block-panel="crafting"]')
      await expect(panel.locator('[data-panel-group="workspace"] .slot')).toHaveCount(9)
      await expect(canvas).toHaveAttribute('data-edits', '2')
      await page.keyboard.press('e')
      await expect(panel).toHaveCount(0)

      if (makeChest) {
        await canvas.click()
        await gatherAboveTable(page, canvas, x, y, z)
        await craftChest(page, panel, pad)
        await page.keyboard.press('e')
        await expect(bag.first()).toHaveAccessibleName(/箱子 × 1/)
        await bag.first().click()
        await bag.nth(1).click()
        await expect(bag.nth(1)).toHaveAccessibleName(/箱子 × 1/)
        await page.keyboard.press('Escape')
        await expect(held).toHaveText('空手')
      }

      await reopen()
      await expect(canvas).toHaveAttribute('data-target', target)
      await expect(held).toHaveText('空手')
      await canvas.click()
      await page.mouse.down()
      await expect(held).toHaveText('工作台', { timeout: 50000 })
      await page.mouse.up()
      await page.keyboard.press('e')
      await expect(bag.first()).toHaveAccessibleName(/工作台 × 1/)
      if (makeChest) await expect(bag.nth(1)).toHaveAccessibleName(/箱子 × 1/)
      await expect(bag.filter({ hasText: /原木|木板/ })).toHaveCount(0)
      if (makeChest) return useChest(page, canvas, target, reopen, pad)

      // Place the recovered table back on the stump. The first edit after reload was its removal.
      await page.keyboard.press('Escape')
      await canvas.click()
      await page.mouse.click(640, 400, { button: 'right' })
      await expect(canvas).toHaveAttribute('data-edits', '2')
      await expect(canvas).toHaveAttribute('data-target', target)
      await gatherAboveTable(page, canvas, x, y, z)
      await craftWoodenPickaxe(page, panel)
      await mineFirstStone(page, canvas, held)
      const checkLoot = async () => {
        await page.keyboard.press('e')
        await expect(bag.nth(2)).toHaveAccessibleName(/木镐 × 1，耐久 58/)
        await expect(bag.filter({ hasText: '圆石' })).toHaveAccessibleName(/圆石 × 1/)
        await expect(bag.filter({ hasText: '石头' })).toHaveCount(0)
      }
      await checkLoot()
      await page.keyboard.press('Escape')
      await reopen()
      await expect(canvas).toHaveAttribute('data-target', '-1765,27,-1016,0,1,0')
      await expect(held).toHaveText('木镐')
      await checkLoot()
    })
  }
})

test('block panels open with a held block without placing or rotating', async ({ page }) => {
  test.setTimeout(160000)
  await checkBlockPanels(page, false)
})
