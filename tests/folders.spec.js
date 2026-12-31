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
async function picker(page) {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = async () =>
      (await navigator.storage.getDirectory()).getDirectoryHandle(globalThis.chosen ?? 'folder', {
        create: true,
      })
    const proto = globalThis.FileSystemDirectoryHandle.prototype
    proto.queryPermission = async function () {
      return this.name === 'folder' && globalThis.denied ? 'denied' : 'granted'
    }
  })
}
test('persisted handles require a matching manifest after permission loss', async ({ page }) => {
  await picker(page)
  await choose(page)
  await page.locator('select').last().selectOption({ label: '选择文件夹' })
  await button(page, '创建').click()
  await expect(page.locator('li')).toContainText('Hill')
  await page.addInitScript(() => (globalThis.denied = true))
  await page.reload()
  await expect(page.locator('li')).toContainText('重新授权')
  await button(page, '管理').click()
  await page.evaluate(() => (globalThis.chosen = 'wrong'))
  await button(page, '重新选择原目录').click()
  await expect(page.getByRole('alert')).toContainText('不匹配')
  await page.evaluate(() => {
    globalThis.chosen = 'folder'
    globalThis.denied = false
  })
  await button(page, '重新选择原目录').click()
  await expect(page.locator('li')).toContainText('Hill')
  await expect(page.locator('li')).not.toContainText('重新授权')
})

test('switch location only after both copies verify', async ({ page }) => {
  await picker(page)
  await choose(page)
  await button(page, '创建').click()
  await button(page, '管理').click()
  await button(page, '复制并切换到文件夹').click()
  await button(page, '管理').click()
  await button(page, '复制并切换到本站').click()
  await button(page, '管理').click()
  await expect(button(page, '复制并切换到文件夹')).toBeVisible()
  expect(
    await page.evaluate(async () => {
      const root = await navigator.storage.getDirectory()
      const other = await root.getDirectoryHandle('folder')
      const [name] = await Array.fromAsync(other.keys())
      const read = async (dir) => (await (await dir.getFileHandle(name)).getFile()).text()
      return (await read(root)) === (await read(other))
    }),
  ).toBe(true)
})
