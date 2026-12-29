import { test, expect } from '@playwright/test'
for (const workers of [true, false]) {
  test('terrain section parity, workers=' + workers, async ({ page }) => {
    await page.addInitScript((enabled) => {
      Object.defineProperty(navigator, 'hardwareConcurrency', { value: 4 })
      if (!enabled) Object.defineProperty(globalThis, 'Worker', { value: undefined })
    }, workers)
    await page.goto('./#/diagnostics')
    await page.getByRole('link', { name: /地形实验室/ }).click()
    await page.getByRole('button', { name: '校验分段' }).click()
    await expect(page.getByRole('status')).toHaveText(
      (workers ? '3 Worker' : '单线程') + ' · 16,384 格一致',
    )
    await page.getByRole('button', { name: '返回' }).click()
    await expect(page.getByRole('dialog')).not.toBeVisible()
  })
}
