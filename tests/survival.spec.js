import { expect, test } from '@playwright/test'
import { checkBlockPanels, checkPairedStorage, simulatePanelPad } from './block-panels.js'
import { simulateLock, openWorldList, selectWorld } from './play-helpers.js'
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : undefined,
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
const look = (page, movementY, movementX = 0) =>
  page.evaluate(
    (delta) => globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', delta)),
    { movementY, movementX },
  )

test('paired storage shows six rows from either half and splits back to three', async ({
  page,
}) => {
  test.setTimeout(60000)
  await checkPairedStorage(page, false)
})

test('a wall torch can be targeted, reloaded and removed without digging the support', async ({
  page,
}) => {
  test.setTimeout(120000)
  await simulateLock(page)
  await page.setViewportSize({ width: 1280, height: 800 })
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill('785')
  await page.getByLabel('模式').selectOption('creative')
  await page.getByText('创建', { exact: true }).click()
  const playing = () =>
    expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', { timeout: 20000 })
  await playing()
  const canvas = page.locator('canvas')
  await page.keyboard.press('e')
  await page.locator('.search-tab').click()
  await page.getByRole('textbox').fill('火把')
  await page.locator('.choices').getByRole('button', { name: '火把', exact: true }).press('8')
  await page.keyboard.press('Escape')
  await page.keyboard.press('8')
  await canvas.click()
  const x = () => canvas.evaluate((el) => Number(el.dataset.eye.split(',')[0]))
  await page.keyboard.down('w')
  await expect.poll(x, { timeout: 40000 }).toBeGreaterThan(-2023.33)
  await page.keyboard.up('w')
  await page.keyboard.down('s')
  await expect.poll(x, { intervals: [30, 30, 30] }).toBeLessThan(-2024.3)
  await page.keyboard.up('s')
  const trunk = '-2023,117,-1016,-1,0,0'
  const torch = /^-2024,117,-1016,/
  await look(page, -155)
  await expect(canvas).toHaveAttribute('data-target', trunk)
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-target', torch)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.getByText('单人游戏')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await playing()
  await expect(canvas).toHaveAttribute('data-target', torch)
  await canvas.click()
  await page.mouse.click(640, 400)
  await expect(canvas).toHaveAttribute('data-target', trunk)
})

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
  await look(page, 600)
  await expect(canvas).toHaveAttribute('data-view', /,-1.56/)
  // Pick up the dirt from the grass, then mine the soil beneath for a bulb.
  await mine(1)
  await expect.poll(height, { timeout: 15000 }).toBeCloseTo(start - 1, 2)
  await expect(bar.locator('strong')).toHaveText('泥土')
  await mine(2)
  await expect.poll(height, { timeout: 15000 }).toBeCloseTo(start - 2, 2)
  await page.keyboard.press('e')
  await expect(page.locator('.route, .backpack details')).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/泥土 × 2/)
  await expect(bag.nth(1)).toHaveAccessibleName(/云根球 × 1/)
  await bag.first().click({ button: 'right' })
  await grid.first().click()
  await bag.nth(1).click()
  await grid.nth(1).click()
  await page.locator('.craft').click()
  await expect(bag.nth(1)).toHaveAccessibleName(/云根铲.*24/)
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('2')
  await expect(bar.locator('strong')).toHaveText('云根铲')
  await mine(3)
  await expect.poll(height, { timeout: 15000 }).toBeCloseTo(start - 3, 2)
  // The experience counter changes language with the rest of the HUD.
  for (const [language, label] of [
    ['en-GB', 'XP 0'],
    ['fr-FR', '经验 0'],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, language)
    await expect(page.locator('.vitals')).toContainText(label)
  }
  await page.keyboard.press('e')
  await expect(bag.nth(1)).toHaveAccessibleName(/云根铲.*23/)
  await page.locator('.backpack .cell').filter({ hasText: '云根球' }).click()
  await page.locator('.eat').click()
  await expect(page.locator('.notice')).toContainText('物品已保留')
  await expect(page.locator('.dispel,.stamina')).toHaveCount(0)
  // No threshold gift. Roof the shaft with the surface block collected on the way down.
  await expect(bag.filter({ hasText: '荧石' })).toHaveCount(0)
  const roofBlock = bag.filter({ hasText: '泥土' })
  await expect(roofBlock).toHaveAccessibleName(/泥土 × 2/)
  const slot = JSON.parse(await roofBlock.getAttribute('data-slot'))[1]
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press(String(slot + 1))
  await expect(bar.locator('strong')).toHaveText('泥土')
  await look(page, -1024)
  await expect(canvas).toHaveAttribute('data-target', /,-1,0,0$/)
  await page.mouse.click(720, 470, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '4')
  await expect(bar.locator('strong')).toHaveText('泥土')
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
  await expect(page.locator('.vitals')).toContainText('经验 0')
  await page.keyboard.press('e')
  await expect(roofBlock).toHaveAccessibleName(/泥土 × 1/)
  await expect(bag.filter({ hasText: '荧石' })).toHaveCount(0)
  await expect(bag.nth(1)).toHaveAccessibleName(/云根铲.*23/)
  await expect(page.locator('.dispel,.stamina')).toHaveCount(0)
})

async function gatherAboveTable(page, canvas, x, y, z, logs) {
  // Look more steeply up the taller oak to stay on the same trunk.
  const turn = logs === 4 ? 692 : 632
  await look(page, -turn)
  for (let i = 0; i < logs; i++) {
    const face = i === 0 ? '-1,0,0' : '0,-1,0'
    await expect(canvas).toHaveAttribute('data-target', [x, y + i + 1, z, face].join(','))
    await page.mouse.down()
    await expect(canvas).toHaveAttribute('data-edits', String(i + 3), { timeout: 50000 })
    await page.mouse.up()
    await expect(page.locator('.hands span[aria-current=true] b')).toHaveText(String(i + 1), {
      timeout: 10000,
    })
  }
  await look(page, turn)
  await expect(canvas).toHaveAttribute('data-target', [x, y, z, -1, 0, 0].join(','))
  await page.mouse.click(640, 400, { button: 'right' })
}

async function makeSprucePlanks(panel) {
  const bar = panel.locator('[data-panel-group="bar"] .slot')
  const take = panel.locator('.output button')
  await bar.first().click()
  await panel.locator('[data-panel-group="workspace"] .slot').first().click()
  await expect(take).toHaveAccessibleName('合成 云杉木板 × 4')
  await take.click({ modifiers: ['Shift'] })
  await panel.locator('.recipe-toggle').click()
  return { bar, take }
}

async function recoverSteps(page, canvas, panel, reopen, stairs) {
  const { bar, take } = await makeSprucePlanks(panel)
  const name = stairs ? '云杉木楼梯' : '云杉木台阶'
  const quantity = stairs ? 4 : 6
  await panel.locator('.recipe-book input[type=search]').fill(name)
  await panel.locator('.recipe-book .results').getByRole('button', { name, exact: true }).click()
  await expect(take).toHaveAccessibleName(`合成 ${name} × ${quantity}`)
  await take.click({ modifiers: ['Shift'] })
  await expect(bar.nth(1)).toHaveAttribute('title', `${name} × ${quantity}`)
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('2')
  await expect(page.locator('.hands strong')).toHaveText(name)
  await digBlock(page, canvas, 5)
  await expect(canvas).toHaveAttribute('data-target', '-2023,116,-1016,0,1,0')
  const count = page.locator('.hands span[aria-current=true] b')
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(count).toHaveText(String(quantity - 1))
  // Aim at the exposed tread or the upper face of the half block.
  await look(page, -96)
  await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,0,1,0')
  if (!stairs) {
    await page.mouse.click(640, 400, { button: 'right' })
    await expect(count).toHaveText('4')
  }
  // Both angles hit the same side of the double slab. Wait for the turn
  // to be sampled before pausing, then verify that it survived the save.
  const originalPitch = () =>
    expect
      .poll(() => canvas.evaluate((el) => Number(el.dataset.view.split(',')[1])))
      .toBeCloseTo(-0.48, 4)
  await look(page, 96)
  await originalPitch()
  await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,-1,0,0')
  await reopen()
  await originalPitch()
  await canvas.click()
  await page.keyboard.press('2')
  await expect(count).toHaveText(stairs ? '3' : '4')
  if (stairs) {
    await look(page, -96)
    await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,0,1,0')
    // The riser above the tread still blocks a nearly horizontal ray.
    await look(page, -64)
    await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,-1,0,0')
    await look(page, 160)
    await originalPitch()
  }
  await digBlock(page, canvas, 1)
  await expect(count).toHaveText(String(quantity), { timeout: 10000 })
  await expect(canvas).toHaveAttribute('data-target', '-2023,116,-1016,0,1,0')
}

async function craftWithSticks(panel, item, index = 2) {
  const { bar, take } = await makeSprucePlanks(panel)
  for (const name of ['木棍', item]) {
    await panel.locator('.recipe-book input[type=search]').fill(name)
    await panel.locator('.recipe-book .results').getByRole('button', { name, exact: true }).click()
    await take.click({ modifiers: ['Shift'] })
  }
  return bar.nth(index)
}

async function useDoor(page, canvas, panel, reopen) {
  const { bar, take } = await makeSprucePlanks(panel)
  const name = '云杉木门'
  await panel.locator('.recipe-book input[type=search]').fill(name)
  await panel.locator('.recipe-book .results').getByRole('button', { name, exact: true }).click()
  await take.click({ modifiers: ['Shift'] })
  await expect(bar.nth(1)).toHaveAttribute('title', '云杉木门 × 3')
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('2')
  await expect(page.locator('.hands strong')).toHaveText(name)
  await digBlock(page, canvas, 5)
  const use = () => page.mouse.click(640, 400, { button: 'right' })
  const count = page.locator('.hands span[aria-current=true] b')
  const lower = '-2023,117,-1016,-1,0,0'
  const stump = '-2023,116,-1016,0,1,0'
  await expect(canvas).toHaveAttribute('data-target', stump)
  await use()
  await expect(count).toHaveText('2')
  await expect(canvas).toHaveAttribute('data-target', lower)
  await use()
  await expect(canvas).toHaveAttribute('data-target', stump)
  await reopen()
  await canvas.click()
  await expect(canvas).toHaveAttribute('data-target', stump)
  await look(page, 0, -220)
  await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,0,0,1')
  await use()
  await expect(canvas).toHaveAttribute('data-target', lower)
  // Break the upper half. The lower half must disappear with it.
  await look(page, -600, 220)
  await expect(canvas).toHaveAttribute('data-target', '-2023,118,-1016,-1,0,0')
  await digBlock(page, canvas, 1)
  await expect(count).toHaveText('3', { timeout: 10000 })
  await look(page, 600)
  await expect(canvas).toHaveAttribute('data-target', stump)
}

async function useFenceGate(page, canvas, panel, reopen) {
  const name = '云杉木栅栏门'
  const slot = await craftWithSticks(panel, name, 1)
  await expect(slot).toHaveAttribute('title', '云杉木栅栏门 × 1')
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('2')
  const held = page.locator('.hands strong')
  await expect(held).toHaveText(name)
  await digBlock(page, canvas, 5)
  const use = () => page.mouse.click(640, 400, { button: 'right' })
  const gate = /^-2023,117,-1016,/
  await use()
  await expect(canvas).toHaveAttribute('data-edits', '6')
  await expect(held).not.toHaveText(name)
  // Aim through the center, then at the folded leaf on the right.
  const rail = '-2023,117,-1016,-1,0,0'
  const beyond = '-2019,116,-1016,0,1,0'
  await look(page, -128)
  await expect(canvas).toHaveAttribute('data-target', rail)
  await use()
  await expect(canvas).toHaveAttribute('data-target', beyond)
  await reopen()
  await canvas.click()
  await expect(canvas).toHaveAttribute('data-target', beyond)
  await look(page, 0, 164)
  await expect(canvas).toHaveAttribute('data-target', '-2023,117,-1016,0,0,-1')
  await use()
  // Keep aiming at the leaf until the host has applied the click.
  await expect(canvas).toHaveAttribute('data-target', rail)
  await look(page, 0, -164)
  await expect
    .poll(() => canvas.evaluate((el) => Number(el.dataset.view.split(',')[0])))
    .toBeCloseTo(0, 4)
  await expect(canvas).toHaveAttribute('data-target', rail)
  await page.mouse.down()
  await expect(canvas).not.toHaveAttribute('data-target', gate, { timeout: 50000 })
  await page.mouse.up()
  // The workbench may have filled the slot vacated by the gate.
  await expect(page.locator('.hands span b')).toHaveCount(3, { timeout: 10000 })
  await page.keyboard.press('e')
  const bag = page.locator('.backpack')
  await expect(bag.getByTitle('云杉木栅栏门 × 1')).toHaveCount(1)
  await expect(bag.getByTitle('工作台 × 1')).toHaveCount(1)
}

async function recoverFence(page, canvas, panel, reopen) {
  const name = '云杉木栅栏'
  const slot = await craftWithSticks(panel, name)
  await expect(slot).toHaveAttribute('title', '云杉木栅栏 × 3')
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('3')
  await expect(page.locator('.hands strong')).toHaveText(name)
  await digBlock(page, canvas, 5)
  const stump = '-2023,116,-1016,0,1,0'
  const post = '-2023,117,-1016,-1,0,0'
  await expect(canvas).toHaveAttribute('data-target', stump)
  const count = page.locator('.hands span[aria-current=true] b')
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(count).toHaveText('2')
  await expect(canvas).toHaveAttribute('data-target', post)
  // The narrow post leaves the front edge of the stump exposed.
  await look(page, 180)
  await expect(canvas).toHaveAttribute('data-target', stump)
  await look(page, -180)
  await expect(canvas).toHaveAttribute('data-target', post)
  await reopen()
  await canvas.click()
  await page.keyboard.press('3')
  await expect(count).toHaveText('2')
  await expect(canvas).toHaveAttribute('data-target', post)
  await digBlock(page, canvas, 1)
  await expect(count).toHaveText('3', { timeout: 10000 })
  await expect(canvas).toHaveAttribute('data-target', stump)
}

async function stripStump(page, canvas, panel, reopen) {
  const slot = await craftWithSticks(panel, '木斧')
  await expect(slot).toHaveAttribute('title', '木斧 × 1，耐久 59')
  await page.keyboard.press('Escape')
  await canvas.click()
  await page.keyboard.press('3')
  await expect(page.locator('.hands strong')).toHaveText('木斧')
  await digBlock(page, canvas, 5)
  await expect(canvas).toHaveAttribute('data-target', '-2023,116,-1016,0,1,0')
  const durability = page.locator('.hands span[aria-current=true] b')
  await expect(durability).toHaveText('58')
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(durability).toHaveText('57')
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(page.locator('.hands b')).toHaveCount(4, { timeout: 10000 })
  const bag = page.locator('.backpack')
  await page.keyboard.press('e')
  await expect(bag.getByTitle('木斧 × 1，耐久 57')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await reopen()
  await canvas.click()
  await page.keyboard.press('3')
  await digBlock(page, canvas, 1)
  await expect(page.locator('.hands b')).toHaveCount(5, { timeout: 10000 })
  await page.keyboard.press('e')
  await expect(bag.getByTitle('去皮云杉原木 × 1')).toHaveCount(1, { timeout: 10000 })
  await expect(bag.getByTitle('木斧 × 1，耐久 56')).toHaveCount(1)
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
  await results.getByRole('button', { name: /^箱子.*不足/ }).click()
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
  await expect(bar.first()).toHaveAttribute('title', '橡木原木 × 4')
  await bar.first().click()
  await grid.first().click()
  await expect(take).toHaveAccessibleName('合成 橡木木板 × 4')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 16')

  await panel.locator('.recipe-toggle').click()
  const search = panel.locator('.recipe-book input[type=search]')
  const results = panel.locator('.recipe-book .results')
  await search.fill('木棍')
  await results.getByRole('button', { name: '木棍', exact: true }).click()
  await expect(take).toHaveAccessibleName('合成 木棍 × 4')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 14')
  await expect(bar.nth(1)).toHaveAttribute('title', '木棍 × 4')

  await search.fill('木镐')
  await results.getByRole('button', { name: '木镐', exact: true }).click()
  for (const i of [0, 1, 2]) await expect(grid.nth(i)).toHaveAttribute('title', '橡木木板 × 1')
  for (const i of [4, 7]) await expect(grid.nth(i)).toHaveAttribute('title', '木棍 × 1')
  await expect(take).toHaveAccessibleName('合成 木镐 × 1，耐久 59')
  await take.click(shift)
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 11')
  await search.fill('箱子')
  await results.getByRole('button', { name: '箱子', exact: true }).click()
  await expect(take).toHaveAccessibleName('合成 箱子 × 1')
  await take.click(shift)
  await expect(bar.nth(3)).toHaveAttribute('title', '箱子 × 1')
  await expect(bar.first()).toHaveAttribute('title', '橡木木板 × 3')
  await expect(bar.nth(1)).toHaveAttribute('title', '木棍 × 2')
  await expect(bar.nth(2)).toHaveAttribute('title', '木镐 × 1，耐久 59')
  await page.keyboard.press('Escape')
  await expect(panel).toHaveCount(0)
}

async function digBlock(page, canvas, edits) {
  await page.mouse.down()
  await expect(canvas).toHaveAttribute('data-edits', String(edits), { timeout: 50000 })
  await page.mouse.up()
}

async function mineFirstStone(page, canvas, held) {
  // Take the table down the shaft. Seed 8522 has grass and three dirt blocks above stone.
  await canvas.click()
  await page.keyboard.press('9')
  await expect(held).toHaveText('空手')
  await digBlock(page, canvas, 7)
  await expect(page.locator('.hands span b')).toHaveCount(5, { timeout: 10000 })
  await look(page, 600)
  await expect(canvas).toHaveAttribute('data-target', '-1765,32,-1016,0,1,0')
  for (let n = 8; n <= 11; n++) await digBlock(page, canvas, n)
  await expect(canvas).toHaveAttribute('data-target', '-1765,28,-1016,0,1,0')

  await page.keyboard.press('3')
  await expect(held).toHaveText('木镐')
  const wear = page.locator('.hands span[aria-current=true] b')
  await expect(wear).toHaveText('59')
  await digBlock(page, canvas, 12)
  await expect(wear).toHaveText('58')
  await expect(canvas).toHaveAttribute('data-target', '-1765,27,-1016,0,1,0')
}

async function smeltStone(page, canvas, reopen, pad) {
  // Six stones down the shaft including the one before reload. Cut a
  // two-block opening on the east for a clear lid and one on the west for the kiln.
  await page.keyboard.press('Escape')
  await canvas.click()
  for (let n = 1; n <= 5; n++) await digBlock(page, canvas, n)
  const chestFace = '-1764,24,-1016,-1,0,0'
  const face = '-1766,24,-1016,1,0,0'
  await look(page, -624)
  await expect(canvas).toHaveAttribute('data-target', chestFace)
  await digBlock(page, canvas, 6)
  await look(page, -500)
  await expect(canvas).toHaveAttribute('data-target', '-1764,25,-1016,-1,0,0')
  await digBlock(page, canvas, 7)
  await look(page, 500)
  await expect(canvas).toHaveAttribute('data-target', '-1763,24,-1016,-1,0,0')
  const use = () => page.mouse.click(640, 400, { button: 'right' })
  const placeAndOpen = async (name, key, edits, target) => {
    await page.keyboard.press(key)
    await expect(page.locator('.hands strong')).toHaveText(name)
    await use()
    await expect(canvas).toHaveAttribute('data-edits', String(edits))
    await expect(canvas).toHaveAttribute('data-target', target)
    await use()
  }
  const shift = { modifiers: ['Shift'] }
  const chest = page.locator('[data-block-panel="storage"]')
  const contents = chest.locator('.workspace')
  const supplies = chest.locator('.bag, .bar')
  await placeAndOpen('箱子', '4', 8, chestFace)
  await expect(supplies.getByTitle('圆石 × 8')).toHaveCount(1, { timeout: 10000 })
  await supplies.getByTitle('橡木木板 × 3').click({ button: 'right' })
  await contents.locator('button').first().click()
  await supplies.getByTitle('木棍 × 2').click(shift)
  await expect(contents.getByTitle('橡木木板 × 2')).toHaveCount(1)
  await expect(contents.getByTitle('木棍 × 2')).toHaveCount(1)
  await expect(supplies.getByTitle('橡木木板 × 1')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await canvas.click()
  await look(page, 0, 1257)
  await expect(canvas).toHaveAttribute('data-target', face)
  await page.keyboard.press('3')
  await digBlock(page, canvas, 9)
  await expect(page.locator('.hands span[aria-current=true] b')).toHaveText('50')
  await placeAndOpen('工作台', '5', 10, face)
  const table = page.locator('[data-block-panel="crafting"]')
  await expect(table.getByTitle('圆石 × 9')).toHaveCount(1, { timeout: 10000 })
  await table.locator('.recipe-toggle').click()
  await table.locator('.recipe-book input[type=search]').fill('熔炉')
  await table.getByRole('button', { name: '熔炉', exact: true }).click()
  await expect(table.locator('.workspace').getByTitle('圆石 × 1')).toHaveCount(8)
  await expect(table.locator('.workspace .slot').nth(4)).toHaveAttribute('title', '空格')
  await table.locator('.output button').click(shift)
  await expect(table.locator('.bar').getByTitle('熔炉 × 1')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await canvas.click()
  await digBlock(page, canvas, 11)
  await placeAndOpen('熔炉', '2', 12, face)
  const panel = page.locator('[data-block-panel="processing"]')
  const input = panel.locator('.workspace button').first()
  const fuel = panel.locator('.workspace button').last()
  const output = panel.locator('.output button')
  const meter = panel.getByRole('meter', { name: '燃料' })
  const progress = panel.getByRole('progressbar')
  const bag = panel.locator('.bag, .bar')
  await expect(input).toBeFocused()
  // The workbench we just mined can reach the backpack after the panel opens.
  // Its pickup invalidates the previous inventory revision.
  await expect(bag.getByTitle('工作台 × 1')).toHaveCount(1, { timeout: 10000 })
  await expect(meter).toHaveAttribute('aria-valuenow', '0')
  await expect(progress).toHaveAttribute('aria-valuenow', '0')
  await bag.getByTitle('圆石 × 1').click()
  await fuel.click()
  await expect(panel.getByRole('status')).toHaveText('操作未完成，物品已保留')
  await expect(panel.locator('.table-cursor')).toHaveAttribute('title', '圆石 × 1')
  await input.click()
  await expect(input).toHaveAttribute('title', '圆石 × 1')
  await bag.getByTitle('橡木木板 × 1').click(shift)
  await expect(fuel).toHaveAttribute('title', '空格')
  await expect(meter).toHaveAttribute('aria-valuenow', /^[1-9]\d*$/)
  await expect(progress).toHaveAttribute('aria-valuenow', /^[4-6]\d$/, { timeout: 60000 })
  await expect(output).toHaveAttribute('title', '空格')
  await page.keyboard.press('Escape')
  await reopen()
  await expect(canvas).toHaveAttribute('data-target', face)
  await canvas.click()
  await page.mouse.click(640, 400, { button: 'right' })
  await expect(fuel).toHaveAttribute('title', '空格')
  await expect(meter).toHaveAttribute('aria-valuenow', /^[1-9]\d*$/)
  await page.setViewportSize({ width: 560, height: 340 })
  await expect(panel).toBeInViewport({ ratio: 1 })
  await expect(output).toHaveAttribute('title', '石头 × 1', { timeout: 90000 })
  await expect(input).toHaveAttribute('title', '空格')
  await expect(progress).toHaveAttribute('aria-valuenow', '0')
  await fuel.focus()
  await pad(15)
  await expect(output).toBeFocused()
  await pad(3)
  await expect(output).toHaveAttribute('title', '空格')
  await expect(bag.getByTitle('石头 × 1')).toHaveCount(1)
  await expect(bag.getByTitle('圆石 × 1')).toHaveCount(0)

  await page.keyboard.press('Escape')
  await page.setViewportSize({ width: 1280, height: 800 })
  await canvas.click()
  await look(page, 0, -1257)
  await expect(canvas).toHaveAttribute('data-target', chestFace)
  await use()
  await supplies.getByTitle('石头 × 1').click(shift)
  await expect(contents.getByTitle('石头 × 1')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await reopen()
  await expect(canvas).toHaveAttribute('data-target', chestFace)
  await canvas.click()
  await use()
  await expect(contents.getByTitle('空格')).toHaveCount(24)
  for (const stack of ['橡木木板 × 2', '木棍 × 2', '石头 × 1'])
    await expect(contents.getByTitle(stack)).toHaveCount(1)
  await expect(supplies.getByTitle(/^(圆石|石头|橡木木板|木棍) ×/)).toHaveCount(0)
  await contents.getByTitle('石头 × 1').click(shift)
  await expect(supplies.getByTitle('石头 × 1')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await canvas.click()
  await look(page, 0, 1257)
  await expect(canvas).toHaveAttribute('data-target', face)
  await use()
  await expect(meter).toHaveAttribute('aria-valuenow', '0', { timeout: 60000 })
  for (const slot of [input, fuel, output]) await expect(slot).toHaveAttribute('title', '空格')
}

test.describe('survival wood', () => {
  // Keep the same CSS layout while reducing raster work on software WebGPU.
  test.use({ deviceScaleFactor: process.env.CV_EDGE ? 1 : 0.5 })
  for (const [seed, x, y, z, species, goal] of [
    ['785', -2023, 117, -1016, '云杉', 'a two-block door'],
    ['785', -2023, 117, -1016, '云杉', 'an open fence gate'],
    ['785', -2023, 117, -1016, '云杉', 'a reloaded fence'],
    ['785', -2023, 117, -1016, '云杉', 'reloaded stairs'],
    ['785', -2023, 117, -1016, '云杉', 'a reloaded double slab'],
    ['785', -2023, 117, -1016, '云杉', 'a stripped log'],
    ['785', -2023, 117, -1016, '云杉', 'a recovered chest'],
    ['8522', -1764, 34, -1016, '橡木', 'smelted stone in storage'],
  ]) {
    test(`from spawn to ${goal}, seed ${seed}`, async ({ page }) => {
      const spruce = seed === '785'
      const pad = await simulatePanelPad(page)
      test.setTimeout(spruce ? 400000 : 600000)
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

      if (spruce) {
        await canvas.click()
        await gatherAboveTable(page, canvas, x, y, z, 2)
        if (goal === 'a two-block door') return useDoor(page, canvas, panel, reopen)
        if (goal === 'an open fence gate') return useFenceGate(page, canvas, panel, reopen)
        if (goal === 'a reloaded fence') return recoverFence(page, canvas, panel, reopen)
        if (goal === 'reloaded stairs') return recoverSteps(page, canvas, panel, reopen, true)
        if (goal === 'a reloaded double slab')
          return recoverSteps(page, canvas, panel, reopen, false)
        if (goal === 'a stripped log') return stripStump(page, canvas, panel, reopen)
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
      if (spruce) await expect(bag.nth(1)).toHaveAccessibleName(/箱子 × 1/)
      await expect(bag.filter({ hasText: /原木|木板/ })).toHaveCount(0)
      if (spruce) return useChest(page, canvas, target, reopen, pad)

      // Place the recovered table back on the stump. The first edit after reload was its removal.
      await page.keyboard.press('Escape')
      await canvas.click()
      await page.mouse.click(640, 400, { button: 'right' })
      await expect(canvas).toHaveAttribute('data-edits', '2')
      await expect(canvas).toHaveAttribute('data-target', target)
      await gatherAboveTable(page, canvas, x, y, z, 4)
      await craftWoodenPickaxe(page, panel)
      await mineFirstStone(page, canvas, held)
      const checkLoot = async () => {
        await page.keyboard.press('e')
        await expect(bag.nth(2)).toHaveAccessibleName(/木镐 × 1，耐久 58/)
        await expect(bag.filter({ hasText: '圆石' })).toHaveAccessibleName(/圆石 × 1/, {
          timeout: 10000,
        })
        await expect(bag.filter({ hasText: '石头' })).toHaveCount(0)
        await expect(bag.filter({ hasText: '荧石' })).toHaveCount(0)
      }
      await checkLoot()
      await page.keyboard.press('Escape')
      await reopen()
      await expect(canvas).toHaveAttribute('data-target', '-1765,27,-1016,0,1,0')
      await expect(held).toHaveText('木镐')
      await checkLoot()
      await smeltStone(page, canvas, reopen, pad)
    })
  }
})

test('block panels open with a held block without placing or rotating', async ({ page }) => {
  test.setTimeout(160000)
  await checkBlockPanels(page, false)
})
