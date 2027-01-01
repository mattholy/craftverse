import { expect, test } from '@playwright/test'
import { existsSync } from 'node:fs'

for (const [locale, name] of [
  ['zh-CN', '反馈 Bug'],
  ['en-US', 'Report a bug'],
  ['fr-FR', '反馈 Bug'],
]) {
  test(
    'home opens the public bug form without attaching user data ' + locale,
    async ({ browser, baseURL }) => {
      const page = await browser.newPage({ locale, baseURL })
      await page.context().route('https://github.com/**', (route) => route.fulfill({ body: 'OK' }))
      await page.goto('./')
      const link = page.getByRole('link', { name })
      await expect(link).toHaveAttribute('rel', 'noopener noreferrer')
      await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
      if (locale === 'zh-CN') await page.screenshot({ path: 'dist/ui/feedback.png' })
      const popup = page.waitForEvent('popup')
      await link.click()
      const tab = await popup
      await tab.waitForLoadState()
      const url = new URL(tab.url())
      expect(url.origin + url.pathname).toBe('https://github.com/mattholy/craftverse/issues/new')
      expect([...url.searchParams.keys()]).toEqual(['template', 'version'])
      const form = url.searchParams.get('template')
      expect(form).toBe('bug_report.yml')
      expect(existsSync('.github/ISSUE_TEMPLATE/' + form)).toBe(true)
      const version = url.searchParams.get('version')
      expect(version).toBeTruthy()
      if (version !== 'local-dev') await expect(page.locator('footer')).toContainText(version)
      await tab.close()
      await page.getByRole('button', { name: /^(选项|Options)/ }).click()
      await expect(link).toHaveCount(0)
      await page.close()
    },
  )
}
