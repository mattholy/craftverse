import { test, expect } from '@playwright/test'
import { openPause, start, simulateLock, selectWorld } from './play-helpers.js'
test.use({
  serviceWorkers: 'block',
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge', args: ['--enable-gpu', '--use-angle=metal'] }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})
const button = (page, name) => page.getByRole('button', { name, exact: true })
const close = (page) => button(page, '保存并返回主菜单').click()
async function head(page) {
  return page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const file = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
    return (await (await dir.getFileHandle(file)).getFile()).text()
  })
}
test('no persistence and quota denial still allow emergency export, retry and rollback', async ({
  page,
}) => {
  test.setTimeout(60000)
  await page.addInitScript(() => {
    navigator.storage.persisted = async () => false
    navigator.storage.persist = async () => false
    globalThis.showSaveFilePicker = async () =>
      (await navigator.storage.getDirectory()).getFileHandle('rescue.cvworld', { create: true })
  })
  await start(page)
  await page.keyboard.press('8')
  await openPause(page)
  await button(page, '手动保存').click()
  await expect(page.locator('[data-save]')).toHaveText('已保存')
  await page.locator('.world-settings').click()
  await expect(page.getByRole('dialog')).toContainText('浏览器可能回收')
  await page.keyboard.press('Escape')
  const original = await head(page)
  await page.route(
    '**/save.worker-*.js',
    async (route) => {
      const response = await route.fetch()
      await route.fulfill({
        response,
        body:
          'navigator.storage.estimate=async()=>({usage:100,quota:100});' + (await response.text()),
      })
    },
    { times: 1 },
  )
  await page.keyboard.press('Escape')
  await page.keyboard.press('9')
  await openPause(page)
  await close(page)
  await expect(page.getByRole('alert')).toContainText('空间不足')
  expect(await head(page)).toBe(original)
  await button(page, '导出上次完整存档（含玩家数据）').click()
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const dir = await navigator.storage.getDirectory()
        try {
          const file = await (await dir.getFileHandle('rescue.cvworld')).getFile()
          const size = new DataView(await file.slice(0, 4).arrayBuffer()).getUint32(0)
          return JSON.parse(await file.slice(4, 4 + size).text()).head
        } catch {
          return ''
        }
      }),
    )
    .toBe(original)
  await button(page, '重试保存').click()
  await expect(page.locator('[data-save]')).toHaveText('已保存')
  await close(page)
  await selectWorld(page)
  await button(page, '管理').click()
  await button(page, '恢复到版本 1').click()
  await expect(page.locator('.shelf')).toContainText('当前存档版本 3')
  await button(page, '返回').click()
  await button(page, '进入').click()
  await expect(page.locator('.hotbar [aria-current=true]')).toHaveText('8')
})
test('bad destination digest cannot replace the edited OPFS source', async ({ page }) => {
  await simulateLock(page)
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = async () =>
      (await navigator.storage.getDirectory()).getDirectoryHandle('folder', { create: true })
  })
  const canvas = await start(page)
  await canvas.click()
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.keyboard.press('Escape')
  await close(page)
  await selectWorld(page)
  await expect(button(page, '管理')).toBeVisible()
  const original = await head(page)
  await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const target = await globalThis.showDirectoryPicker()
    const file = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.dat'))
    const out = await (await target.getFileHandle(file, { create: true })).createWritable()
    await out.write('corrupt')
    await out.close()
  })
  await button(page, '管理').click()
  await button(page, '复制并切换到文件夹').click()
  await expect(page.getByRole('alert')).toBeVisible()
  await button(page, '返回').click()
  await expect(button(page, '进入')).toBeEnabled()
  expect(await head(page)).toBe(original)
})

// Pause a real OPFS writer after write() but before close(). Closing the tab
// destroys its Worker, including the stream holding the unpublished candidate.
for (const suffix of ['.dat', '.pending', '.json']) {
  test('tab loss before publishing ' + suffix, async ({ page, context }) => {
    test.setTimeout(45000)
    await simulateLock(page)
    const canvas = await start(page)
    await page.keyboard.press('8')
    await openPause(page)
    await button(page, '手动保存').click()
    await expect(page.locator('[data-save]')).toHaveText('已保存')
    const original = await head(page)
    await page.route('**/save.worker-*.js', async (route) => {
      const response = await route.fetch()
      const pause = `const prototype=FileSystemFileHandle.prototype
const openStream=prototype.createWritable
prototype.createWritable=async function(...args){
 const stream=await openStream.apply(this,args)
 if(this.name.endsWith(${JSON.stringify(suffix)})){
  stream.close=async()=>{new BroadcastChannel('interrupt').postMessage(true);await new Promise(()=>{})}
 }
 return stream
};\n`
      await route.fulfill({ response, body: pause + (await response.text()) })
    })
    await page.evaluate(() => {
      globalThis.interrupt = new globalThis.BroadcastChannel('interrupt')
      globalThis.interrupt.onmessage = () => (globalThis.stalled = true)
    })
    await page.keyboard.press('Escape')
    await canvas.click()
    await page.mouse.click(640, 360, { button: 'right' })
    await expect(canvas).toHaveAttribute('data-edits', '1')
    await page.keyboard.press('Escape')
    await button(page, '手动保存').click()
    await page.waitForFunction(() => globalThis.stalled)
    await page.close()
    const next = await context.newPage()
    await next.goto('./')
    expect(await head(next)).toBe(original)
    await selectWorld(next)
    await button(next, '进入').click()
    await expect(next.locator('.hotbar [aria-current=true]')).toHaveText('8', { timeout: 15000 })
    await close(next)
    await selectWorld(next)
    await expect(button(next, '管理')).toBeVisible()
  })
}
