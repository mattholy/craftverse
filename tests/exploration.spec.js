import { expect, test } from '@playwright/test'
import { readTiles } from '../game/client/default-tiles.ts'
import { start } from './play-helpers.js'
test.use({
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge' }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})
test('pins and explored chunks persist across reload', async ({ page }) => {
  const canvas = await start(page)
  const faces = readTiles('game/content/resources')
  const defaults = Object.keys(faces).length
  expect(defaults).toBe(35)
  expect(Object.values(faces).flat().every(Boolean)).toBe(true)
  await expect(canvas).toHaveAttribute('data-tiles', String(defaults))
  if (defaults >= 26) {
    await expect(page.locator('.hotbar .cube').first()).toHaveCSS('background-image', /data:image/)
  }
  const open = async (count) => {
    await page.keyboard.press('e')
    if (count >= 26) {
      await expect(page.locator('.choices i').first()).toHaveCSS('background-image', /data:image/)
    }
    await page.getByRole('button', { name: '探索地图' }).click()
    await expect(page.locator('.tiles span')).toHaveCount(121)
  }
  await open(defaults)
  const pin = page.locator('.pin')
  await pin.click()
  const point = await page.locator('.atlas li').textContent()
  await page.keyboard.press('Escape')
  await page.keyboard.press('f')
  // Climb while crossing the hillside and its tree canopy.
  await page.keyboard.down('Space')
  await page.keyboard.down('w')
  await expect
    .poll(async () => Number((await canvas.getAttribute('data-eye')).split(',')[0]), {
      timeout: 12000,
    })
    .toBeGreaterThan(-2029)
  await page.keyboard.up('w')
  await page.keyboard.up('Space')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  const shipped = Object.keys(readTiles('game/content/resources')).length
  await expect(canvas).toHaveAttribute('data-tiles', String(shipped))
  await open(shipped)
  await expect(page.locator('.atlas li')).toHaveText(point)
  await expect(page.locator('.marked:not(.here)')).toHaveCount(1)
  await expect(page.locator('.atlas')).not.toContainText('已探索 1 个区块')
})

test('a reload in a second dimension keeps the world and return pin', async ({ page }) => {
  const canvas = await start(page)
  const open = async () => {
    await page.keyboard.press('e')
    await page.getByRole('button', { name: '探索地图' }).click()
  }
  await open()
  await page.locator('.pin').click()
  const home = await page.locator('.atlas strong').innerText()
  await page.getByRole('button', { name: '前往熔岩深界' }).click()
  await expect(page.locator('.atlas li')).toHaveCount(0)
  const below = await page.locator('.atlas strong').innerText()
  expect(below).not.toEqual(home)
  await page.keyboard.press('Escape')
  await expect
    .poll(async () => Number((await canvas.getAttribute('data-eye')).split(',')[0]))
    .toBeGreaterThan(-150)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await open()
  await expect(page.locator('.atlas strong')).toHaveText(below)
  await page.getByRole('button', { name: '前往浮空边境' }).click()
  await expect(page.locator('.atlas strong')).not.toHaveText(below)
  await page.getByRole('button', { name: '前往主世界' }).click()
  await expect(page.locator('.atlas strong')).toHaveText(home)
  await expect(page.locator('.here.marked')).toHaveCount(1)
})

test('night start advances to dawn and reopening keeps the new clock', async ({ page }) => {
  test.setTimeout(60000)
  await page.goto('./')
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('从夜晚开始').check()
  await page.getByText('创建', { exact: true }).click()
  async function map() {
    await page.getByRole('button', { name: '进入' }).click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await page.keyboard.press('e')
    await page.getByRole('button', { name: '探索地图' }).click()
  }
  await map()
  await expect(page.locator('.atlas')).toContainText('夜晚')
  await page.getByRole('button', { name: '休息到日出' }).click()
  await expect(page.locator('.atlas')).toContainText('白天')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await map()
  await expect(page.locator('.atlas')).toContainText('白天')
})
