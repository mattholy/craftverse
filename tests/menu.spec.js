import { test, expect } from '@playwright/test'
test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })
for (const [locale, empty, retry] of [
  ['zh-CN', '还没有本地世界', '重新检测'],
  ['en-US', 'No local worlds', 'Check again'],
  ['fr-FR', '还没有本地世界', '重新检测'],
]) {
  test('empty list and GPU recovery ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    await page.addInitScript(() =>
      Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true }),
    )
    await page.goto('./')
    await expect(page.locator('.shelf')).toContainText(empty)
    const check = page.getByRole('button', { name: retry })
    await expect(check).toBeVisible()
    await page.evaluate(() => delete navigator.gpu)
    await check.click()
    await expect(page.locator('.shelf a')).toHaveCount(0)
    await page.close()
  })
}
test('storage denial has an independent retry', async ({ page }) => {
  await page.addInitScript(() =>
    Object.defineProperty(globalThis.indexedDB, 'open', { value: undefined, configurable: true }),
  )
  await page.goto('./')
  await expect(page.getByRole('button', { name: '重新读取' })).toBeVisible()
  await page.evaluate(() => delete globalThis.indexedDB.open)
  await page.getByRole('button', { name: '重新读取' }).click()
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
})
test('validates 64-bit seeds and never overwrites a normalized name', async ({ page }) => {
  await page.goto('./')
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill('West')
  await page.getByLabel('种子').fill('18446744073709551616')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('种子')
  await page.getByLabel('种子').fill('18446744073709551615')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByLabel('从夜晚开始').check()
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('li')).toContainText('生存')
  await page.reload()
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(' west ')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('同名')
  await page.getByText('取消').click()
  await expect(page.locator('li')).toContainText('18446744073709551615')
  const files = await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    return Array.fromAsync(root.keys())
  })
  expect(files).toHaveLength(1)
})
