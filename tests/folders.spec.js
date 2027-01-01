import { openWorldList } from './play-helpers.js'
import { test, expect } from '@playwright/test'

test('world selection uses only site storage and never opens legacy folder handles', async ({
  page,
}) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'gpu', { value: undefined })
    globalThis.showDirectoryPicker = () => {
      throw new Error('unexpected directory request')
    }
  })
  await page.goto('./')
  await openWorldList(page)
  const button = (name) => page.getByRole('button', { name, exact: true })
  await expect(button('连接目录')).toHaveCount(0)
  await button('新建世界').click()
  await expect(page.getByLabel('存储位置')).toHaveCount(0)
  await page.getByLabel('世界名称').fill('Hill')
  await page.getByLabel('种子').fill('42')
  await button('创建').click()
  const row = page.locator('.world-row')
  await expect(row).toContainText('Hill')
  await page.evaluate(async () => {
    const folder = await (
      await navigator.storage.getDirectory()
    ).getDirectoryHandle('external', { create: true })
    await folder.getFileHandle('untouched', { create: true })
    const request = globalThis.indexedDB.open('craftverse-worlds')
    await new Promise((resolve, reject) => {
      request.onsuccess = () => {
        const tx = request.result.transaction('entries', 'readwrite')
        tx.objectStore('entries').put(
          {
            id: crypto.randomUUID(),
            name: 'Outside',
            night: false,
            mode: 'creative',
            seed: '1',
            folder,
          },
          'outside',
        )
        tx.oncomplete = () => {
          request.result.close()
          resolve()
        }
        tx.onabort = reject
      }
      request.onerror = reject
    })
  })
  await page.reload()
  await openWorldList(page)
  await expect(row).toHaveCount(1)
  await expect(row).not.toContainText('浏览器私有空间')
  await expect(row).toContainText('Hill')
  await expect(page.locator('.storage-warning')).toBeVisible()
  const icon = await row.locator('i').boundingBox()
  const text = await row.locator(':scope > span').boundingBox()
  expect(Math.abs(icon.height - text.height)).toBeLessThan(2)
  expect(Math.abs(icon.width - icon.height)).toBeLessThan(2)
  await page.screenshot({ path: 'dist/ui/world-list.png' })
  const search = page.getByPlaceholder('搜索世界名称')
  await search.fill('Outside')
  await expect(row).toHaveCount(0)
  await search.fill('hill')
  await row.click()
  await button('编辑世界').click()
  await expect(button('导出世界')).toBeEnabled()
  await expect(page.getByRole('dialog')).not.toContainText('目录')
  expect(
    await page.evaluate(
      async () =>
        (
          await (
            await (await navigator.storage.getDirectory()).getDirectoryHandle('external')
          ).getFileHandle('untouched')
        ).name,
    ),
  ).toBe('untouched')
})
