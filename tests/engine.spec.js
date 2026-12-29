import { test, expect } from '@playwright/test'

test('executes the Rust build probe in Chromium', async ({ page }) => {
  const wasm = page.waitForResponse((response) => response.url().endsWith('.wasm'))
  await page.goto('./#/diagnostics')
  expect((await wasm).ok()).toBe(true)
  await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
  await expect(page.getByTestId('probe')).toHaveText(
    (process.env.CV_VERSION ?? 'local-dev') + ' · Worker #1',
  )
})
