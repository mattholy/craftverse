import { test, expect } from '@playwright/test'
import { openPause, openWorldList, selectWorld, start } from './play-helpers.js'

test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })

for (const locale of ['en-US', 'fr-FR']) {
  test('world configuration and creation share tabs ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    const en = locale === 'en-US'
    await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
    await page.goto('./')
    await openWorldList(page)
    const button = (name) => page.getByRole('button', { name, exact: true })
    await button(en ? 'Create world' : '新建世界').click()
    const first = page.getByRole('tab').first()
    await expect(first).toHaveText(en ? 'General' : '基础设置')
    await expect(first).toHaveAttribute('aria-selected', 'true')
    await page.getByLabel(en ? 'World name' : '世界名称').fill('River')
    await page.getByLabel(en ? 'Seed' : '种子').fill('hello')
    await page.getByLabel(en ? 'Start at night' : '从夜晚开始').check()
    await first.press('ArrowRight')
    await expect(page.getByRole('tab').last()).toHaveAttribute('aria-selected', 'true')
    await first.click()
    await expect(page.getByLabel(en ? 'Start at night' : '从夜晚开始')).toBeChecked()
    await button(en ? 'Create' : '创建').click()
    await selectWorld(page, 'River')
    await button(en ? 'Manage' : '管理').click()
    await expect(button(en ? 'Export world' : '导出世界')).toBeVisible()
    await button(en ? 'World configuration' : '世界配置').click()
    await expect(page.getByLabel(en ? 'Seed' : '种子')).toHaveValue('11831194018420276491')
    await expect(page.getByLabel(en ? 'Seed' : '种子')).not.toBeEditable()
    await expect(page.getByLabel(en ? 'Start at night' : '从夜晚开始')).toHaveCount(0)
    await page.getByLabel(en ? 'World name' : '世界名称').fill('Discard')
    await button(en ? 'Cancel' : '取消').click()
    await expect(page.getByRole('listitem')).toContainText('River')
    await page.close()
  })
}

test('world edits convert saved characters and preserve snapshots across mode changes', async ({
  page,
}) => {
  test.setTimeout(90000)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const quit = async () => {
    await openPause(page)
    await page.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(page.locator('.home')).toBeVisible()
  }
  await start(page)
  await quit()
  for (const [mode, title] of [
    ['survival', '生存'],
    ['creative', '创造'],
    ['survival', '生存'],
  ]) {
    await selectWorld(page)
    await button('管理').click()
    await button('世界配置').click()
    await page.getByLabel('世界名称').fill('Renamed')
    await page.getByLabel('模式').selectOption(mode)
    await button('完成').click()
    await expect(page.getByRole('listitem')).toContainText('Renamed')
    await expect(page.getByRole('listitem')).toContainText(title)
    await button('管理').click()
    await expect(page.getByRole('dialog').locator('time')).toHaveCount(2)
    await page.getByRole('dialog').locator('[data-back]').click()
    await button('进入').click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await quit()
    await page.reload()
  }
})
