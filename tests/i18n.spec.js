import { test, expect } from '@playwright/test'

test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })
test.describe('English browser preferences', () => {
  test.use({ locale: 'en-GB' })
  test('translates diagnostics and all labs including Rust failures', async ({ page }) => {
    const errors = []
    page.on('pageerror', (e) => errors.push(e.message))
    page.on('console', (m) => {
      if (m.text().includes('intlify')) errors.push(m.text())
    })
    await page.goto('./')
    await expect(page.locator('html')).toHaveAttribute('lang', 'en-US')
    await expect(page.locator('footer')).toContainText('Ready')
    await page.getByText('Options…').click()
    await page.getByRole('button', { name: /System check/ }).click()
    await expect(page.getByTestId('transport')).toHaveText(/API|streams|datagrams|restricted/)
    await expect(page.getByRole('dialog')).not.toContainText(/\p{Script=Han}/u)
    await page.goto('./#/terrain')
    await expect(page.getByRole('dialog').locator('canvas')).toHaveAccessibleName(
      /Live ridge elevation samples for seed 42/,
    )
    await page.getByRole('button', { name: 'Check sections' }).click({ timeout: 20000 })
    await expect(page.getByRole('status')).toContainText('16,384 matching cells')
    await page.goto('./#/gpu')
    await expect(page.getByRole('status')).toHaveText('Lighthouse Island · Rendered', {
      timeout: 15000,
    })
    await page.goto('./#/materials')
    await page.getByRole('button', { name: 'Test invalid swap' }).click()
    await expect(page.locator('.notice')).toContainText('Textures must be 8×8')
    await page.goto('./#/lighting')
    await expect(page.getByRole('dialog').getByRole('status')).toHaveText('Rendered', {
      timeout: 15000,
    })
    await page.getByRole('combobox').selectOption('invalid')
    await expect(page.getByRole('dialog').getByRole('status')).toHaveText(
      'Invalid effect graph. Restored the default pipeline.',
    )
    expect(errors).toEqual([])
  })

  test('translates an existing notice on languagechange without reloading', async ({ page }) => {
    await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
    await page.goto('./#/gpu')
    await expect(page.getByRole('alert')).toContainText('WebGPU is unavailable')
    const change = (languages) =>
      page.evaluate((list) => {
        Object.defineProperty(navigator, 'languages', { value: list, configurable: true })
        globalThis.dispatchEvent(new Event('languagechange'))
      }, languages)
    await change(['fr-FR', 'zh-TW'])
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN')
    await expect(page.getByRole('alert')).toContainText('未提供 WebGPU')
    await change(['de-DE', 'en'])
    await expect(page.getByRole('alert')).toContainText('WebGPU is unavailable')
    await expect(page.getByRole('button', { name: 'Reconnect' })).toBeVisible()
  })
})

test.describe('unsupported browser language', () => {
  test.use({ locale: 'fr-FR' })
  test('defaults to Simplified Chinese', async ({ page }) => {
    await page.goto('./')
    await expect(page.locator('html')).toHaveAttribute('lang', 'zh-CN')
    await page.getByText('选项…').click()
    await expect(page.getByRole('button', { name: /环境检测/ })).toBeVisible()
    await expect(page.locator('footer')).toContainText('已就绪')
  })
})
