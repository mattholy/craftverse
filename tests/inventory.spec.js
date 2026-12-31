import { test, expect } from '@playwright/test'
import { start } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
async function reenter(page) {
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('e')
}

test('mouse and keyboard share transfers, drops, selection cancellation and OPFS state', async ({
  page,
}) => {
  await start(page)
  await page.keyboard.press('e')
  const bag = page.locator('.backpack .cell')
  const chest = page.locator('.chest .cell')
  await bag.nth(0).click({ button: 'right' })
  await chest.nth(0).click()
  await expect(chest.first()).toHaveAccessibleName(/雪松木 × 1$/)
  await bag.nth(0).press('Space')
  await chest.nth(0).press('Enter')
  await expect(chest.first()).toHaveAccessibleName(/雪松木 × 2$/)
  await bag.nth(4).click({ modifiers: ['Shift'] })
  await bag.nth(5).press('Shift+Enter')
  await expect(chest.nth(1)).toHaveAccessibleName(/耐久 42/)
  await expect(chest.nth(2)).toHaveAccessibleName(/耐久 16/)
  await bag.nth(1).press('q')
  await bag.nth(0).click()
  await expect(bag.first()).toHaveAttribute('aria-pressed', 'true')
  await reenter(page)
  await expect(bag.first()).toHaveAttribute('aria-pressed', 'false')
  await expect(bag.first()).toHaveAccessibleName(/雪松木 × 10$/)
  await expect(chest.first()).toHaveAccessibleName(/雪松木 × 2$/)
  await expect(chest.nth(2)).toHaveAccessibleName(/耐久 16/)
  await page.getByRole('button', { name: /拾取 岩石/ }).click()
  await expect(bag.nth(1)).toHaveAccessibleName(/岩石 × 8$/)
  for (const [tag, label] of [
    ['en-GB', /Personal chest slot 2, Stone pick × 1, durability 42/],
    ['fr-FR', /个人箱第 2 格，石镐 × 1，耐久 42/],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(chest.nth(1)).toHaveAccessibleName(label)
  }
  await page.screenshot({ path: 'dist/inventory/workshop.png' })
})

test('standard controller alone opens, transfers, splits, crafts and resumes', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'getGamepads', {
      value: () => [
        {
          connected: true,
          index: 0,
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
  const first = page.locator('.backpack .cell').first()
  await expect(first).toBeFocused()
  await press(15, 3)
  await expect(page.locator('.chest .cell').first()).toHaveAccessibleName(/岩石 × 8/)
  await press(14, 2, 13, 13, 13, 13, 13)
  await expect(page.locator('.grid .cell').first()).toBeFocused()
  await press(0, 13, 13)
  await expect(page.locator('.craft')).toBeFocused()
  await press(0)
  await expect(first).toHaveAccessibleName(/雪松木 × 11/)
  await expect(page.locator('.backpack .cell').nth(1)).toHaveAccessibleName(/木板 × 4/)
  await press(1)
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'false')
})

test('crafting preview rejects missing inputs and returns the empty jar once', async ({ page }) => {
  await start(page)
  await page.keyboard.press('e')
  await page.locator('.recipes').click()
  await expect(page.locator('.grid')).toContainText('返还空罐')
  const bag = page.locator('.backpack .cell')
  const grid = page.locator('.grid .cell')
  const craft = page.locator('.craft')
  await bag.nth(6).click({ button: 'right' })
  await grid.nth(2).click()
  await expect(craft).toBeDisabled()
  await bag.first().click({ button: 'right' })
  await grid.nth(1).click()
  await expect(craft).toHaveText('合成 灯 × 1')
  await reenter(page)
  await craft.click()
  await expect(craft).toBeDisabled()
  await expect(bag.nth(7)).toHaveAccessibleName(/灯 × 1/)
  await expect(bag.nth(8)).toHaveAccessibleName(/空罐 × 1/)
  await expect(bag.nth(6)).toHaveAccessibleName(/树脂罐 × 2/)
  await expect(grid.nth(1)).toHaveAccessibleName(/空格/)
})

test('kiln pauses with inventory, resumes saved work and persists output until collected', async ({
  page,
}) => {
  test.setTimeout(60000)
  await start(page)
  await page.keyboard.press('e')
  const bag = page.locator('.backpack .cell')
  const kiln = page.locator('.kiln .cell')
  const meter = page.locator('.kiln progress')
  const collect = page.locator('.collect')
  const live = page.locator('.firing')
  await bag.nth(1).click()
  await kiln.first().click()
  await expect(page.locator('.notice')).toContainText('物品已保留')
  await expect(bag.nth(1)).toHaveAccessibleName(/岩石 × 8/)
  await bag.nth(2).click()
  await kiln.first().click()
  await bag.first().click({ button: 'right' })
  await kiln.nth(1).click()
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
  await page.getByText('新建世界').click()
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).click()
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('Tab')
  await expect(page.locator('.inventory')).toBeVisible()
  await expect(page.locator('.catalog')).toHaveCount(0)
  await expect(page.locator('.hotbar')).toHaveCount(0)
  await page.locator('.backpack .cell').nth(2).press('Space')
  await page.locator('.kiln .cell').first().press('Enter')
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
