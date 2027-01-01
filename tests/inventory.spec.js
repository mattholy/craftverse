import { test, expect } from '@playwright/test'
import { openPause, start, openWorldList, selectWorld } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
async function reenter(page, catalog = false) {
  await page.keyboard.press('Escape')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('e')
  if (catalog) await page.locator('.personal-tab').click()
}

test('fresh inventory halves, distributes, gathers, swaps, drops and returns held stacks', async ({
  page,
}) => {
  await start(page)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  const bag = page.locator('.backpack .cell')
  const hand = page.locator('.carried')
  const right = { button: 'right' }
  await expect(bag).toHaveCount(36)
  await expect(page.locator('.chest,.kiln,.firing')).toHaveCount(0)
  await expect(page.locator('.inventory')).not.toContainText(/随身工坊|个人箱|砖窑|体力/)
  await page.screenshot({ path: 'dist/ui/creative.png' })
  await bag.first().click(right)
  await expect(bag.first()).toHaveAccessibleName(/云杉原木 × 6$/)
  await expect(hand).toContainText('6')
  await bag.nth(9).click(right)
  await expect(hand).toContainText('5')
  const drag = async (button, slots) => {
    await bag.nth(slots[0]).hover()
    await page.mouse.down({ button })
    for (const i of slots.slice(1)) await bag.nth(i).hover()
    await page.mouse.up({ button })
  }
  await drag('left', [10, 11, 10])
  await expect(hand).toContainText('1')
  for (const i of [10, 11]) await expect(bag.nth(i)).toHaveAccessibleName(/云杉原木 × 2$/)
  await bag.first().click()
  await bag.nth(10).dblclick()
  await expect(hand).toContainText('12')
  await drag('right', [10, 11, 12])
  await expect(hand).toContainText('9')
  await bag.first().click()
  await bag.nth(4).click({ modifiers: ['Shift'] })
  await expect(bag.nth(9)).toHaveAccessibleName(/耐久 42/)
  await bag.nth(9).hover()
  await page.keyboard.press('6')
  await expect(bag.nth(9)).toHaveAccessibleName(/耐久 16/)
  await expect(bag.nth(5)).toHaveAccessibleName(/耐久 42/)
  await bag.nth(1).hover()
  await page.keyboard.press('q')
  await expect(bag.nth(1)).toHaveAccessibleName(/石头 × 7/)
  await page.keyboard.press('Control+q')
  await expect(bag.nth(1)).toHaveAccessibleName(/空格/)
  await bag.first().click()
  await reenter(page, true)
  await expect(hand).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/云杉原木 × 9$/)
  for (const n of [1, 7]) await page.getByRole('button', { name: '拾取 石头 × ' + n }).click()
  await expect(bag.nth(1)).toHaveAccessibleName(/石头 × 8$/)
  for (const [tag, label] of [
    ['en-GB', /Stone pick × 1, durability 42/],
    ['fr-FR', /石镐 × 1，耐久 42/],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(bag.nth(5)).toHaveAccessibleName(label)
  }
})
test('creative drag fills stacks, previews overflow and leaves survival transfers separate', async ({
  page,
}) => {
  await start(page)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  const bag = page.locator('.backpack .cell')
  const hand = page.locator('.carried')
  await bag.first().hover()
  await page.mouse.down({ button: 'middle' })
  for (const i of [10, 11]) await bag.nth(i).hover()
  await page.mouse.up({ button: 'middle' })
  const limit = Number(await hand.locator('b').textContent())
  expect(limit).toBeGreaterThan(12)
  for (const i of [10, 11]) await expect(bag.nth(i).locator('b')).toHaveText(String(limit))
  await page.mouse.click(8, 8, { button: 'right' })
  await expect(hand).toContainText(String(limit - 1))
  await page.mouse.click(8, 8)
  await expect(hand).toHaveCount(0)
  await bag.nth(10).hover()
  await page.keyboard.press('q')
  await expect(bag.nth(10).locator('b')).toHaveText(String(limit - 1))
  await bag.first().click()
  await bag.nth(10).hover()
  await page.mouse.down()
  await bag.nth(12).hover()
  await expect(bag.nth(10).locator('.capped')).toHaveText(String(limit))
  await expect(bag.nth(12).locator('b')).toHaveText('6')
  await expect(hand).toContainText('5')
  await page.mouse.up()
  await expect(hand).toContainText('5')
  await bag.nth(12).dblclick({ modifiers: ['Shift'] })
  await expect(bag.nth(9).locator('b')).toHaveText(String(limit))
  await expect(bag.nth(10).locator('b')).toHaveText(String(limit))
  await expect(bag.nth(11).locator('b')).toHaveText('6')
  await expect(hand).toContainText('5')
  await page.mouse.click(8, 8)
  await page.locator('.to-catalog').click()
  await page
    .locator('.choices button')
    .first()
    .click({ modifiers: ['Shift'] })
  await expect(hand).toBeVisible()
})

test('standard controller alone opens, transfers, splits, crafts and resumes', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'getGamepads', {
      value: () => [
        {
          connected: true,
          index: 0,
          id: 'DualSense Wireless Controller',
          mapping: 'standard',
          axes: [0, 0, 0, 0],
          buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: globalThis.padKey === i })),
        },
      ],
    })
  })
  const press = (...keys) =>
    page.evaluate(async (keys) => {
      const frame = () =>
        new Promise((r) =>
          globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(r)),
        )
      for (const key of keys) {
        globalThis.padKey = key
        await frame()
        globalThis.padKey = -1
        await frame()
      }
    }, keys)
  await start(page)
  await press(-1, 2)
  await expect(page.locator('.bag-hints kbd[data-key="×"]')).toBeVisible()
  await expect(page.locator('.personal-tab')).toBeFocused()
  await press(0)
  const first = page.locator('.backpack .cell').first()
  await expect(first).toBeFocused()
  await expect(page.locator('.inventory .key-guide kbd')).toHaveText(['×', '□', '△', '○'])
  await press(15, 3)
  await expect(page.locator('.backpack .cell').nth(9)).toHaveAccessibleName(/石头 × 8/)
  await press(14, 2, 13, 13, 13, 13)
  await expect(page.locator('.grid .cell').first()).toBeFocused()
  await press(2, 13, 13)
  await expect(page.locator('.craft')).toBeFocused()
  await press(0)
  await expect(first).toHaveAccessibleName(/云杉原木 × 6/)
  await expect(page.locator('.backpack .cell').nth(1)).toHaveAccessibleName(/木板 × 4/)
  await press(1)
  await expect(page.locator('.key-guide kbd[data-key="R2"]')).toBeVisible()
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'false')
})

test('crafting preview rejects missing inputs and returns the empty jar once', async ({ page }) => {
  await start(page)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(page.locator('.recipes')).toHaveCount(0)
  const bag = page.locator('.backpack .cell')
  const grid = page.locator('.grid .cell')
  const craft = page.locator('.craft')
  await bag.nth(6).click()
  await grid.nth(2).click({ button: 'right' })
  await bag.nth(6).click()
  await expect(craft).toBeDisabled()
  await bag.first().click()
  await grid.nth(1).click({ button: 'right' })
  await bag.first().click()
  await expect(craft).toHaveText('合成 荧石 × 1')
  await reenter(page, true)
  await craft.click()
  await expect(craft).toBeDisabled()
  await expect(bag.nth(7)).toHaveAccessibleName(/荧石 × 1/)
  await expect(bag.nth(8)).toHaveAccessibleName(/空罐 × 1/)
  await expect(bag.nth(6)).toHaveAccessibleName(/树脂罐 × 2/)
  await expect(grid.nth(1)).toHaveAccessibleName(/空格/)
})

test('optional processor pauses with inventory, resumes saved work and persists output until collected', async ({
  page,
}) => {
  test.setTimeout(60000)
  await page.goto('./?profile=p10')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('e')
  const bag = page.locator('.backpack .cell')
  const kiln = page.locator('.kiln .cell')
  const meter = page.locator('.kiln progress')
  const collect = page.locator('.collect')
  const live = page.locator('.firing')
  await bag.nth(1).click()
  await kiln.first().click()
  await expect(page.locator('.notice')).toContainText('物品已保留')
  await bag.nth(1).click()
  await expect(bag.nth(1)).toHaveAccessibleName(/岩石 × 8/)
  await bag.nth(2).click()
  await kiln.first().click()
  await bag.first().click()
  await kiln.nth(1).click({ button: 'right' })
  await bag.first().click()
  await expect(meter).toHaveAttribute('value', '0')
  await page.screenshot({ path: 'dist/inventory/kiln.png' })
  await page.keyboard.press('Escape')
  await expect
    .poll(async () => Number(await live.getAttribute('data-progress', { timeout: 4000 })))
    .toBeGreaterThan(10)
  await page.keyboard.press('e')
  const paused = Number(await meter.getAttribute('value'))
  expect(paused).toBeGreaterThan(10)
  await reenter(page)
  expect(Number(await meter.getAttribute('value'))).toBeGreaterThanOrEqual(paused)
  await expect(kiln.first()).toHaveAccessibleName(/泥土 × 8/)
  await expect(kiln.nth(1)).toHaveAccessibleName(/雪松木 × 1/)
  await page.keyboard.press('Escape')
  await expect(live).toBeVisible()
  await expect(live).toBeHidden({ timeout: 20000 })
  await page.keyboard.press('e')
  await expect(collect).toHaveText('取出 红砖 × 1')
  await reenter(page)
  await expect(kiln.first()).toHaveAccessibleName(/泥土 × 7/)
  await expect(kiln.nth(1)).toHaveAccessibleName(/空格/)
  await collect.click()
  await expect(collect).toBeDisabled()
  await expect(bag.nth(2)).toHaveAccessibleName(/红砖 × 1/)
})

test('archived P08 survival has its own workshop without the creative catalog and localizes kiln controls', async ({
  page,
}) => {
  await page.goto('./?profile=p08')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('e')
  await expect(page.locator('.inventory')).toBeVisible()
  await expect(page.locator('.catalog')).toHaveCount(0)
  await expect(page.locator('.hotbar')).toHaveCount(0)
  await page.locator('.backpack .cell').nth(2).press('Space')
  await page.locator('.kiln .cell').first().press('Space')
  await reenter(page)
  await expect(page.locator('.vitals')).toHaveCount(0)
  for (const [tag, label, input, button] of [
    ['en-US', 'Brick kiln', /Input slot 1, Soil × 1/, 'No output'],
    ['es-ES', '砖窑', /原料第 1 格，泥土 × 1/, '暂无成品'],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(page.getByRole('progressbar')).toHaveAccessibleName(label)
    await expect(page.locator('.kiln .cell').first()).toHaveAccessibleName(input)
    await expect(page.locator('.collect')).toHaveText(button)
  }
})
