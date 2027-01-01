import { openWorldList, selectWorld } from './play-helpers.js'
import { test, expect } from '@playwright/test'
// Exercise catalog management without starting a session or writing player records.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
})
const button = (page, name) => page.getByRole('button', { name, exact: true })
async function choose(page) {
  await page.goto('./')
  await openWorldList(page)
  await button(page, '新建世界').click()
  await page.getByLabel('世界名称').fill('Hill')
  await page.getByLabel('种子').fill('42')
}
test('no picker leaves site storage available', async ({ page }) => {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = undefined
  })
  await choose(page)
  await expect(page.getByLabel('存储位置')).toHaveCount(0)
  await button(page, '创建').click()
  await expect(page.locator('li')).toContainText('Hill')
})
test('cancelling a picker leaves no empty world', async ({ page }) => {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = async () => {
      throw new DOMException('', 'AbortError')
    }
  })
  await page.goto('./')
  await openWorldList(page)
  await button(page, '连接目录').click()
  await expect(button(page, '连接目录')).toBeEnabled()
  await expect(page.getByRole('alert')).toHaveCount(0)
  await page.reload()
  await openWorldList(page)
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
async function attachFolder(page) {
  await page.goto('./')
  await openWorldList(page)
  await page.evaluate(async () => {
    const folder = await globalThis.showDirectoryPicker()
    const id = crypto.randomUUID()
    const file = await folder.getFileHandle('craftverse-' + id + '.json', { create: true })
    const out = await file.createWritable()
    await out.write(
      JSON.stringify({ version: 1, id, name: 'Hill', seed: '42', mode: 'creative', night: false }),
    )
    await out.close()
  })
  await button(page, '连接目录').click()
  await expect(page.locator('li')).toContainText('Hill')
}
test('persisted handles require a matching manifest after permission loss', async ({ page }) => {
  await picker(page)
  await attachFolder(page)
  await expect(page.locator('li')).toContainText('Hill')
  await page.addInitScript(() => (globalThis.denied = true))
  await page.reload()
  await openWorldList(page)
  await expect(page.locator('li')).toContainText('重新授权')
  await selectWorld(page)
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
  await attachFolder(page)
  await selectWorld(page)
  await button(page, '管理').click()
  await button(page, '复制并切换到本站').click()
  await selectWorld(page)
  await button(page, '管理').click()
  await expect(button(page, '导出世界')).toBeEnabled()
  await expect(button(page, '复制并切换到文件夹')).toHaveCount(0)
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

test('two origins attach the same disk directory read-only', async ({ browser, baseURL }) => {
  const { mkdtempDisposableSync, writeFileSync, readFileSync, readdirSync } =
    await import('node:fs')
  const { tmpdir } = await import('node:os')
  const folder = mkdtempDisposableSync(tmpdir() + '/cv-folder-')
  const id = crypto.randomUUID()
  const file = 'craftverse-' + id + '.json'
  const raw = JSON.stringify({
    version: 1,
    id,
    name: 'Across',
    seed: '42',
    mode: 'creative',
    night: false,
  })
  writeFileSync(folder.path + '/' + file, raw)
  try {
    for (const origin of [baseURL, baseURL.replace('127.0.0.1', 'localhost')]) {
      const page = await browser.newPage({ locale: 'zh-CN' })
      if (origin !== baseURL)
        await page.route('**/*', (route) =>
          route.continue({ url: route.request().url().replace('localhost', '127.0.0.1') }),
        )
      await page.addInitScript(() => (globalThis.showDirectoryPicker = () => globalThis.attached))
      await page.goto(origin)
      await page.evaluate(() => {
        globalThis.addEventListener('dragover', (e) => e.preventDefault())
        globalThis.addEventListener('drop', (e) => {
          e.preventDefault()
          const handle = e.dataTransfer.items[0].getAsFileSystemHandle()
          globalThis.attached = handle
        })
      })
      const client = await page.context().newCDPSession(page)
      for (const type of ['dragEnter', 'dragOver', 'drop'])
        await client.send('Input.dispatchDragEvent', {
          type,
          x: 50,
          y: 50,
          data: { items: [], files: [folder.path], dragOperationsMask: 1 },
        })
      await openWorldList(page)
      await button(page, '连接目录').click()
      await expect(page.locator('li')).toContainText('Across')
      await expect(button(page, '进入')).toBeDisabled()
      await selectWorld(page)
      await button(page, '管理').click()
      await expect(page.locator('.shelf')).toContainText('并发')
      await button(page, '复制并切换到本站').click()
      await expect(page.locator('li')).toContainText('Across')
      await expect(page.locator('li')).not.toContainText('只读')
      await page.close()
    }
    expect(readdirSync(folder.path)).toEqual([file])
    expect(readFileSync(folder.path + '/' + file, 'utf8')).toBe(raw)
  } finally {
    folder.remove()
  }
})
