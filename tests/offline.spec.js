import { openWorldList, selectWorld } from './play-helpers.js'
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
  await openWorldList(cold)
  await cold.getByText('新建世界').click()
  await cold.getByLabel('种子').fill('42')
  await cold.getByText('创建', { exact: true }).click()
  const waitForWorld = async () => {
    await expect(cold.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
  }
  await waitForWorld()
  const canvas = cold.locator('canvas')
  await canvas.click()
  await cold.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  const hit = await canvas.getAttribute('data-target')
  await cold.keyboard.press('Escape')
  await cold.getByRole('button', { name: '保存并返回主菜单' }).click()
  await openWorldList(cold)
  await expect(cold.locator('li')).toHaveCount(1)
  await cold.reload()
  await selectWorld(cold)
  await cold.getByText('进入', { exact: true }).click()
  await waitForWorld()
  await expect(canvas).toHaveAttribute('data-target', hit)
})

test('failed update keeps the old offline shell, then save before activation', async ({
  page,
  context,
  baseURL,
}) => {
  test.setTimeout(60000)
  const { createServer } = await import('node:http')
  const { once } = await import('node:events')
  const base = new URL(baseURL).pathname
  const manifest = await (await fetch(baseURL + 'offline.json')).json()
  const worker = await (await fetch(baseURL + 'sw.js')).text()
  const html = await (await fetch(baseURL)).text()
  let generation = 'one'
  const server = createServer(async (req, res) => {
    const path = req.url.slice(base.length)
    const document = html.replace('<body', '<body data-release="' + generation + '"')
    if (!path) return res.writeHead(200, { 'Content-Type': 'text/html' }).end(document)
    if (path === 'sw.js') {
      const next = {
        ...manifest,
        files: { ...manifest.files, 'index.html': hash(document) },
        id: hash(generation),
      }
      return res
        .writeHead(200, { 'Content-Type': 'text/javascript' })
        .end(worker.replace(JSON.stringify(manifest), JSON.stringify(next)))
    }
    if (generation === 'broken' && path.includes('gpu_bg')) return res.writeHead(503).end()
    const data = await fetch(baseURL + path)
    res
      .writeHead(data.status, { 'Content-Type': data.headers.get('Content-Type') ?? 'text/plain' })
      .end(Buffer.from(await data.arrayBuffer()))
  })
  server.listen(0, '127.0.0.1')
  await once(server, 'listening')
  try {
    await page.goto('http://127.0.0.1:' + server.address().port + base)
    await page.evaluate(async () => {
      await navigator.serviceWorker.ready
    })
    await page.reload()
    const update = () =>
      page.evaluate(async () => {
        const reg = await navigator.serviceWorker.ready
        const ready = new Promise((resolve) =>
          reg.addEventListener(
            'updatefound',
            () => {
              const worker = reg.installing
              worker.addEventListener('statechange', () => {
                if (['installed', 'redundant'].includes(worker.state)) resolve(worker.state)
              })
            },
            { once: true },
          ),
        )
        await reg.update()
        return ready
      })
    const button = (name) => page.getByRole('button', { name, exact: true })
    await button('登录').click()
    await button('创建角色').click()
    await page.getByLabel('昵称').fill('Keeper')
    await page.getByLabel('本地口令').fill('cache-test-only')
    await page.getByLabel('确认口令').fill('cache-test-only')
    await button('保存').click()
    await expect(page.locator('.card[data-current=true]')).toContainText('Keeper')
    await button('返回').click()
    await page.evaluate(async () => {
      await globalThis.caches.open('other-app')
      await globalThis.caches.open('craftverse-pack-library')
    })
    generation = 'broken'
    expect(await update()).toBe('redundant')
    await context.setOffline(true)
    await page.reload()
    await expect(page.locator('body')).toHaveAttribute('data-release', 'one')
    await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
    await openWorldList(page)
    await page.getByText('新建世界').click()
    await page.getByText('创建', { exact: true }).click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await page.keyboard.press('9')
    await context.setOffline(false)
    await page.evaluate(async () => {
      await (await navigator.serviceWorker.ready).update().catch(() => {})
    })
    generation = 'two'
    await page.evaluate(async () => {
      await (await navigator.serviceWorker.ready).update()
    })
    await page.getByText('有新版本 · 保存并更新').click({ timeout: 12000 })
    await expect(page.locator('body')).toHaveAttribute('data-release', 'two', { timeout: 15000 })
    await expect(page.getByRole('button', { name: '角色管理，共 1 个角色' })).toBeVisible()
    await expect(page.locator('.identity-link span')).toHaveText('1')
    const keys = await page.evaluate(() => globalThis.caches.keys())
    expect(keys).toContain('other-app')
    expect(keys).toContain('craftverse-pack-library')
    expect(keys.filter((k) => k.startsWith('craftverse-app:'))).toHaveLength(1)
    expect(keys.some((k) => k.endsWith(hash('two')))).toBe(true)
    generation = 'three'
    expect(await update()).toBe('installed')
    const first = page.locator('.title-actions > button').first()
    await expect(first).toHaveText('有新版本 · 立即更新')
    await expect(first).toHaveClass(/positive/)
    await first.click()
    await expect(page.locator('body')).toHaveAttribute('data-release', 'three')
    await selectWorld(page)
    await page.getByText('进入', { exact: true }).click()
    await expect(page.locator('.hotbar strong')).toHaveText('荧石', { timeout: 15000 })
  } finally {
    server.closeAllConnections()
    server.close()
  }
})

test('persistent browser restarts offline with localized world transfers', async ({ baseURL }) => {
  test.setTimeout(60000)
  const { chromium } = await import('@playwright/test')
  const { mkdtempDisposableSync } = await import('node:fs')
  const { tmpdir } = await import('node:os')
  const profile = mkdtempDisposableSync(tmpdir() + '/cv-cold-')
  try {
    for (const offline of [false, true]) {
      const context = await chromium.launchPersistentContext(profile.path, {
        offline,
        locale: 'en-GB',
        ...(process.env.CV_EDGE ? { channel: 'msedge' } : {}),
      })
      try {
        const page = context.pages()[0]
        const response = await page.goto(baseURL)
        if (offline) expect(response.fromServiceWorker()).toBe(true)
        await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
        if (!offline) {
          await page.evaluate(async () => {
            await navigator.serviceWorker.ready
          })
          continue
        }
        await openWorldList(page)
        await page.getByRole('button', { name: 'Import world' }).click()
        await page.locator('input[type=file]').setInputFiles({
          name: 'truncated.cvworld',
          mimeType: 'application/octet-stream',
          buffer: Buffer.from('bad'),
        })
        await expect(page.getByRole('alert')).toContainText('Damaged')
        await page.evaluate(() => {
          Object.defineProperty(navigator, 'languages', { value: ['fr-FR'] })
          globalThis.dispatchEvent(new Event('languagechange'))
        })
        await expect(page.getByRole('alert')).toContainText('世界文件损坏')
        await page.getByText('取消').click()
        await expect(page.locator('.storage-warning')).toContainText('清除站点数据')
      } finally {
        await context.close()
      }
    }
  } finally {
    profile.remove()
  }
})
