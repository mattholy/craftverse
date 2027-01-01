import { expect, test } from '@playwright/test'
import { start, openWorldList, pauseHost, selectWorld } from './play-helpers.js'
test.use({
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge' }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})
test('creative tabs cover the palette and hotbar changes survive reload', async ({ page }) => {
  const canvas = await start(page)
  await expect(canvas).toHaveAttribute('data-tiles', '0')
  await page.keyboard.press('e')
  const browser = page.locator('.creative-browser')
  await expect(browser.locator('h3')).toHaveText('建筑方块')
  await expect(browser.locator('.tab')).toHaveCount(13)
  await expect(browser.locator('.atlas,.grid,.recipes,.backpack')).toHaveCount(0)
  await expect(browser).not.toContainText(/查看配方|探索地图/)
  const choices = browser.locator('.choices button')
  await expect(choices).toHaveCount(45)
  await expect(choices.first()).toHaveAccessibleName('橡木原木')
  await choices.first().hover()
  await page.mouse.wheel(0, 100)
  await expect(browser.getByRole('slider')).toHaveValue('1')
  await browser.locator('.all-tab').click()
  await expect(browser.getByRole('slider')).toHaveAttribute('max', '124')
  await browser.locator('.search-tab').click()
  await browser.getByRole('textbox').fill('黄色羊毛')
  await expect(choices).toHaveCount(3)
  await browser
    .locator('.choices')
    .getByRole('button', { name: '黄色羊毛', exact: true })
    .press('3')
  const bar = browser.locator('.quickbar button')
  await expect(bar).toHaveCount(9)
  await expect(bar.nth(2)).toHaveAccessibleName('黄色羊毛')
  await bar.first().click()
  await page.keyboard.press('Escape')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('e')
  await expect(bar.nth(2)).toHaveAccessibleName('黄色羊毛')
  await expect(bar.first()).toHaveAccessibleName('空格')
})

test('a reload in a second dimension keeps the world and return destination', async ({ page }) => {
  const canvas = await start(page)
  const command = await pauseHost(page)
  expect((await command('atlas')).instance).toBe('craftverse:world:overworld')
  expect(await command({ travel: 'craftverse:world:nether', entry: false })).toBe('ok')
  expect((await command('atlas')).instance).toBe('craftverse:world:nether')
  await page.locator('.resume').click()
  await expect
    .poll(async () => Number((await canvas.getAttribute('data-eye')).split(',')[0]))
    .toBeGreaterThan(-150)
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  const reopened = await pauseHost(page)
  expect((await reopened('atlas')).instance).toBe('craftverse:world:nether')
  expect(await reopened({ travel: 'craftverse:world:end', entry: false })).toBe('ok')
  expect((await reopened('atlas')).instance).toBe('craftverse:world:end')
  expect(await reopened({ travel: 'craftverse:world:overworld', entry: false })).toBe('ok')
  expect((await reopened('atlas')).instance).toBe('craftverse:world:overworld')
})

test('night start advances to dawn and reopening keeps the new clock', async ({ page }) => {
  test.setTimeout(60000)
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await page.getByLabel('从夜晚开始').check()
  await page.getByText('创建', { exact: true }).click()
  async function waitForWorld() {
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    return pauseHost(page)
  }
  const command = await waitForWorld()
  expect((await command('climate')).night).toBe(true)
  await page.locator('.world-settings').click()
  const dialog = page.getByRole('dialog', { name: '世界设置' })
  await expect(dialog.getByLabel('角色模式')).toBeVisible()
  await expect(dialog.locator('.world-actions, [data-travel]')).toHaveCount(0)
  await expect(dialog).not.toContainText(/主世界|夜晚|晴朗|降雨|休息到日出|前往下界/)
  await page.keyboard.press('Escape')
  expect(await command('rest')).toBe('ok')
  expect((await command('climate')).night).toBe(false)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  const reopened = await waitForWorld()
  expect((await reopened('climate')).night).toBe(false)
})
