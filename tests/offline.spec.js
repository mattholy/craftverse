import { test, expect } from '@playwright/test'
import { createHash } from 'node:crypto'
const hash = (bytes) => createHash('sha256').update(bytes).digest('hex')
test('one scoped offline generation covers the full application', async ({ request, baseURL }) => {
  const { id, ...release } = await (await request.get('offline.json')).json()
  expect(id).toBe(hash(JSON.stringify(release)))
  expect(release.base).toBe(new URL(baseURL).pathname)
  const files = Object.keys(release.files)
  expect(files).toContain('index.html')
  expect(files.filter((n) => n.endsWith('.wasm')).length).toBeGreaterThanOrEqual(3)
  expect(files.some((n) => n.includes('save.worker-'))).toBe(true)
  for (const [name, digest] of Object.entries(release.files)) {
    expect(new URL(name, baseURL).href.startsWith(baseURL)).toBe(true)
    expect(hash(await (await request.get(name)).body())).toBe(digest)
  }
})

test.use({
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge', args: ['--enable-gpu', '--use-angle=metal'] }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})
test('cold offline navigation can create, edit, save and reopen', async ({
  page,
  context,
  baseURL,
}) => {
  test.setTimeout(60000)
  await page.goto('./')
  await page.evaluate(async () => {
    await navigator.serviceWorker.ready
  })
  await context.setOffline(true)
  const cold = await context.newPage()
  const { simulateLock } = await import('./play-helpers.js')
  await simulateLock(cold)
  await page.close()
  await cold.goto(baseURL)
  await expect(cold.locator('footer')).toHaveAttribute('data-state', 'ready')
  await cold.getByText('新建世界').click()
  await cold.getByLabel('种子').fill('42')
  await cold.getByText('创建', { exact: true }).click()
  const enter = async () => {
    await cold.getByText('进入', { exact: true }).click()
    await expect(cold.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
  }
  await enter()
  const canvas = cold.locator('canvas')
  await canvas.click()
  await cold.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  const hit = await canvas.getAttribute('data-target')
  await cold.keyboard.press('Escape')
  await cold.getByRole('button', { name: '保存并返回主菜单' }).click()
  await expect(cold.locator('li')).toHaveCount(1)
  await cold.reload()
  await enter()
  await expect(canvas).toHaveAttribute('data-target', hit)
})
