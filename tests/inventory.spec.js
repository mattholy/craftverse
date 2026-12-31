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
