import { test, expect, chromium } from '@playwright/test'
import { mkdtempDisposableSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { simulateLock } from './play-helpers.js'

const args = ['--enable-unsafe-webgpu', '--use-angle=swiftshader']
test.use({ launchOptions: { args } })
async function session(path, baseURL, run) {
  const context = await chromium.launchPersistentContext(path, { baseURL, locale: 'zh-CN', args })
  try {
    const page = context.pages()[0]
    await simulateLock(page)
    await page.goto('./')
    await run(page)
  } finally {
    await context.close()
  }
}
async function create(page, name, seed) {
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(name)
  await page.getByLabel('种子').fill(seed)
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('li').filter({ hasText: name })).toContainText(seed)
}
async function enter(page, name) {
  await page.locator('li').filter({ hasText: name }).getByText('进入').click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  return page.locator('canvas')
}
async function leave(page) {
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(page.getByText('新建世界')).toBeVisible()
}
const state = (canvas) =>
  canvas.evaluate((el) => [el.dataset.eye, el.dataset.target, el.dataset.view])
test('two edited worlds survive full browser restart', async ({ baseURL }) => {
  test.setTimeout(90000)
  const profile = mkdtempDisposableSync(join(tmpdir(), 'cv-opfs-'))
  const worlds = [
    ['River', '42'],
    ['Summit', '18446744073709551615'],
  ]
  const saved = new Map()
  try {
    await session(profile.path, baseURL, async (page) => {
      for (const [name, seed] of worlds) {
        await create(page, name, seed)
        const canvas = await enter(page, name)
        await canvas.click()
        await page.keyboard.press('f')
        await expect(canvas).toHaveAttribute('data-flying', 'true')
        const before = await state(canvas)
        await page.keyboard.down('d')
        await expect.poll(() => state(canvas)).not.toEqual(before)
        await page.keyboard.up('d')
        const original = (await state(canvas))[1]
        await page.mouse.click(640, 360, { button: name === 'River' ? 'right' : 'left' })
        await expect(canvas).toHaveAttribute('data-edits', '1')
        await page.keyboard.press('Escape')
        const after = await state(canvas)
        expect(after[1]).not.toEqual(original)
        saved.set(name, after)
        await leave(page)
      }
    })
    await session(profile.path, baseURL, async (page) => {
      for (const [name, seed] of worlds.reverse()) {
        await expect(page.locator('li').filter({ hasText: name })).toContainText(seed)
        const canvas = await enter(page, name)
        await expect.poll(() => state(canvas)).toEqual(saved.get(name))
        await expect(canvas).toHaveAttribute('data-flying', 'true')
        await leave(page)
      }
    })
  } finally {
    profile.remove()
  }
})
test('rebuild OPFS catalog after deletion, isolate damaged files and repair stale entries', async ({
  page,
}) => {
  await page.goto('./')
  await create(page, 'First', '1')
  await create(page, 'Other', '2')
  await enter(page, 'Other')
  await leave(page)
  await page.evaluate(async () => {
    await new Promise((resolve, reject) => {
      const drop = globalThis.indexedDB.deleteDatabase('craftverse-worlds')
      drop.onsuccess = resolve
      drop.onerror = reject
    })
    const dir = await navigator.storage.getDirectory()
    const file = await dir.getFileHandle('craftverse-broken.json', { create: true })
    const out = await file.createWritable()
    await out.write('{')
    await out.close()
  })
  await page.reload()
  await expect(page.locator('li')).toHaveCount(2)
  await expect(page.getByRole('alert')).toContainText('已跳过 1')
  await page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const open = globalThis.indexedDB.open('craftverse-worlds')
        open.onsuccess = () => {
          const db = open.result
          const tx = db.transaction('entries', 'readwrite')
          const store = tx.objectStore('entries')
          const count = store.count()
          count.onsuccess = () => {
            if (count.result !== 2) tx.abort()
            else {
              store.put(null, 'first')
              store.put({ id: 'bogus' }, 'other')
            }
          }
          tx.onabort = reject
          tx.oncomplete = resolve
          db.close()
        }
      }),
  )
  await page.reload()
  await expect(page.locator('li')).toHaveCount(2)
  await enter(page, 'Other')
  await leave(page)
  await enter(page, 'First')
})
