import { expect, test } from '@playwright/test'
import { simulateLock, openWorldList, selectWorld } from './play-helpers.js'
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : undefined,
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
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
  const look = async (movementY) =>
    page.evaluate(
      (movementY) =>
        globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementY })),
      movementY,
    )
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
  await look(600)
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
  await look(-1024)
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
