import { test, expect } from '@playwright/test'
const button = (page, name) => page.getByRole('button', { name, exact: true })
async function choose(page) {
  await page.goto('./')
  await button(page, '新建世界').click()
  await page.getByLabel('世界名称').fill('Hill')
  await page.getByLabel('种子').fill('42')
}
test('no picker leaves site storage available', async ({ page }) => {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = undefined
  })
  await choose(page)
  await expect(page.locator('option').filter({ hasText: '选择文件夹' })).toBeDisabled()
  await button(page, '创建').click()
  await expect(page.locator('li')).toContainText('Hill')
})
test('cancelling a picker leaves no empty world', async ({ page }) => {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = async () => {
      throw new DOMException('', 'AbortError')
    }
  })
  await choose(page)
  await page.locator('select').last().selectOption({ label: '选择文件夹' })
  await button(page, '创建').click()
  await expect(button(page, '创建')).toBeEnabled()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.reload()
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
})
