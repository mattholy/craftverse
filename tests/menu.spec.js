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
