import { openPause, openWorldList, selectWorld } from './play-helpers.js'
import { expect, test } from '@playwright/test'

test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })

// Exercise catalog management without starting a session or writing player records.
test.beforeEach(async ({ page }) => {
  await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
})
const button = (page, name) => page.getByRole('button', { name, exact: true })
async function create(page, name) {
  await button(page, '新建世界').click()
  await page.getByLabel('世界名称').fill(name)
  await button(page, '创建').click()
  await expect(page.getByRole('listitem').filter({ hasText: name })).toBeVisible()
}
async function files(page) {
  return page.evaluate(async () =>
    (await Array.fromAsync((await navigator.storage.getDirectory()).keys())).sort(),
  )
}

test('deletion requires confirmation and removes only the selected site save', async ({ page }) => {
  await page.goto('./')
  await openWorldList(page)
  await create(page, 'Keep')
  const [keep] = await files(page)
  await create(page, 'Hill')
  const head = (await files(page)).find((name) => name !== keep)
  const extra = head + '.rev-old'
  await page.evaluate(
    async ([head, extra]) => {
      const dir = await navigator.storage.getDirectory()
      for (const name of [
        head + '.pending',
        head + '.rev-0',
        head.slice(0, -5) + '-' + 'b'.repeat(64) + '.dat',
        extra,
      ])
        await dir.getFileHandle(name, { create: true })
    },
    [head, extra],
  )
  const before = await files(page)
  await page.getByRole('searchbox').fill('kee')
  await expect(page.getByRole('listitem')).toHaveText([/Keep/])
  await expect(button(page, '删除世界')).toBeDisabled()
  await page.getByRole('searchbox').fill('')
  await selectWorld(page, 'Hill')
  await button(page, '删除世界').click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toHaveAccessibleName('删除世界')
  await expect(dialog).toHaveAccessibleDescription(/Hill/)
  await expect(dialog).toContainText('Hill')
  await expect(dialog.locator('p')).toHaveCSS(
    'font-size',
    await button(dialog, '取消').evaluate((el) => globalThis.getComputedStyle(el).fontSize),
  )
  await expect(button(dialog, '取消')).toBeFocused()
  await page.keyboard.press('Escape')
  await expect(dialog).toHaveCount(0)
  await expect(button(page, '删除世界')).toBeFocused()
  expect(await files(page)).toEqual(before)
  await button(page, '删除世界').click()
  await button(dialog, '确认删除').click()
  await expect(page.getByRole('listitem')).toHaveText([/Keep/])
  expect(await files(page)).toEqual([keep, extra].sort())
  await page.reload()
  await openWorldList(page)
  await expect(page.getByRole('listitem')).toHaveText([/Keep/])
  await create(page, 'Hill')
})

test('a busy world cannot be deleted and a failure to remove the head preserves the save', async ({
  page,
}) => {
  await page.goto('./')
  await openWorldList(page)
  await create(page, 'Busy')
  const [file] = await files(page)
  await page.evaluate(async (file) => {
    const dir = await navigator.storage.getDirectory()
    await dir.getFileHandle(file + '.rev-1', { create: true })
    await new Promise((resolve) => {
      navigator.locks.request(
        'craftverse-play-' + file.slice(11, -5),
        () =>
          new Promise((release) => {
            globalThis.release = release
            resolve()
          }),
      )
    })
  }, file)
  const before = await files(page)
  async function remove() {
    await button(page, '删除世界').click()
    await button(page, '确认删除').click()
  }
  await remove()
  await expect(page.getByRole('alert')).toContainText('占用')
  await page.evaluate(() => {
    globalThis.release()
    globalThis.FileSystemDirectoryHandle.prototype.removeEntry = async () => {
      throw new DOMException('', 'NotAllowedError')
    }
  })
  await remove()
  await expect(page.getByRole('alert')).toContainText('无法写入')
  expect(await files(page)).toEqual(before)
})

test('disconnecting a read-only folder preserves its files and allows reattachment', async ({
  page,
}) => {
  await page.addInitScript(() => {
    globalThis.showDirectoryPicker = async () =>
      (await navigator.storage.getDirectory()).getDirectoryHandle('external', { create: true })
  })
  await page.goto('./')
  await openWorldList(page)
  await page.evaluate(async () => {
    const dir = await globalThis.showDirectoryPicker()
    const id = crypto.randomUUID()
    const file = await dir.getFileHandle('craftverse-' + id + '.json', { create: true })
    const writer = await file.createWritable()
    await writer.write(
      JSON.stringify({
        version: 1,
        id,
        name: 'Outside',
        seed: '42',
        mode: 'creative',
        night: false,
      }),
    )
    await writer.close()
  })
  await button(page, '连接目录').click()
  await selectWorld(page, 'Outside')
  await expect(button(page, '删除世界')).toHaveCount(0)
  await button(page, '断开连接').click()
  await button(page, '确认断开').click()
  await expect(page.getByText('还没有本地世界。')).toBeVisible()
  await button(page, '连接目录').click()
  await expect(page.getByRole('listitem')).toContainText('Outside')
})

test.describe('saved world revisions', () => {
  test('a stale confirmation cannot delete progress saved in another tab', async ({
    page,
    context,
  }) => {
    await page.goto('./')
    await openWorldList(page)
    await create(page, 'River')
    await button(page, '删除世界').click()
    const other = await context.newPage()
    await other.goto('./')
    await selectWorld(other, 'River')
    await button(other, '进入').click()
    await expect(other.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await other.keyboard.press('9')
    await openPause(other)
    await other.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(other.locator('.home')).toBeVisible()
    await other.close()
    const saved = await files(page)
    expect(saved.some((name) => name.endsWith('.dat'))).toBe(true)
    await button(page, '确认删除').click()
    await expect(page.getByRole('alert')).toContainText('存档已更新')
    expect(await files(page)).toEqual(saved)
    await page.reload()
    await selectWorld(page, 'River')
    await button(page, '删除世界').click()
    await button(page, '确认删除').click()
    await expect(page.getByText('还没有本地世界。')).toBeVisible()
    expect(await files(page)).toEqual([])
  })
})
