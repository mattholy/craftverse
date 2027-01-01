import { readFile } from 'node:fs/promises'
import { expect, test } from '@playwright/test'
import { openPause, openWorldList } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})

test('paused world keeps a long resource list and the selected pack independently visible', async ({
  page,
}) => {
  test.setTimeout(60000)
  const icon = await readFile('game/builtin/trail/icon.png', 'base64')
  const key = 'craftverse.ui.packages.1'
  const longName = '远山 · ' + 'Mountain'.repeat(11)
  const packs = Array.from({ length: 20 }, (_, i) => ({
    format: 1,
    id: 'peak-' + String(i + 1).padStart(2, '0'),
    name: i === 18 ? longName : '山地配色 ' + (i + 1),
    version: [1, 0, i],
    type: ['resource'],
    resources: i === 18 ? ['theme', 'shader'] : ['theme'],
    config: i === 18 ? 'ui/config.json' : undefined,
    short_desc: '山地主题',
    icon: 'assets/icon.png',
  }))
  const glow = {
    'resources/effects.json': JSON.stringify({
      passes: [{ op: 'bloom', input: 'color', output: 'glow' }],
    }),
    'ui/config.json': JSON.stringify({
      format: 1,
      fields: [
        {
          key: 'strength',
          type: 'integer',
          target: 'bloom.intensity',
          min: 0,
          max: 100,
          default: 42,
          label: { 'zh-CN': '辉光强度'.repeat(24), 'en-US': 'Bloom intensity' },
        },
      ],
    }),
  }
  // Seed only the installed archives. The editor validates, enables and ranks them.
  const library = packs.map((manifest) => ({
    worlds: [],
    files: {
      source: {
        'manifest.cv.json': JSON.stringify(manifest),
        'assets/icon.png': icon,
        'resources/ui/theme.json': JSON.stringify({ format: 1, tokens: { surface: '#102342' } }),
        ...(manifest.config ? glow : {}),
      },
    },
  }))
  await page.goto('./')
  await openWorldList(page)
  await page.evaluate(
    ([key, data]) => localStorage.setItem(key, data),
    [key, JSON.stringify(library)],
  )
  await page.getByRole('button', { name: '新建世界' }).click()
  await page.getByRole('tab', { name: '资源包设置' }).click()
  for (const { id } of packs) {
    await page.locator(`[data-package="${id}"] [data-action=add]`).click()
  }
  await page.getByRole('button', { name: '创建', exact: true }).click()
  await expect(page.locator('.hotbar')).toHaveAttribute('data-theme', 'peak-20', { timeout: 20000 })
  await openPause(page)
  await page.locator('.world-settings').click()
  const dialog = page.locator('.world-overview')
  const back = dialog.locator('[data-back]')
  const panel = dialog.locator('.readonly-packs')
  const list = panel.locator('.pack-list')
  const rows = list.locator('button[data-id]')
  const article = panel.locator('article[data-package]')
  const search = panel.getByRole('searchbox')
  const stored = () => page.evaluate((key) => localStorage.getItem(key), key)
  const original = await stored()
  await panel.locator('[data-kind=textures]').click()
  await expect(rows).toHaveCount(21)
  await expect(rows.first()).toHaveAttribute('data-id', 'peak-20')
  await expect(rows.last()).toContainText('默认材质包')
  for (const [width, height, name] of [
    [1280, 720, 'paused-many'],
    [390, 700, 'paused-narrow'],
  ]) {
    await page.setViewportSize({ width, height })
    await rows.first().click()
    await rows.first().press('ArrowDown')
    await expect(article).toHaveCount(1)
    await expect(article).toHaveAttribute('data-package', 'peak-19')
    await expect(article).toContainText(longName)
    await expect(article.locator('dd')).toHaveText('42')
    await expect(article.locator('button, input, select')).toHaveCount(0)
    for (const area of [dialog, panel, list, article]) {
      expect(await area.evaluate((el) => el.scrollWidth <= el.clientWidth + 1)).toBe(true)
    }
    await expect(back).toBeInViewport({ ratio: 0.99 })
    await expect(article).toBeInViewport({ ratio: 0.99 })
    await page.screenshot({ path: `dist/p19-selection/menu/${name}.png` })
    if (width === 390) {
      const offset = await list.evaluate((el) => el.scrollTop)
      await rows.nth(1).press('ArrowRight')
      await expect(article).toBeFocused()
      await article.press('End')
      await expect.poll(() => article.evaluate((el) => el.scrollTop)).toBeGreaterThan(0)
      await expect(article.locator('dt')).toBeInViewport()
      await expect(back).toBeInViewport({ ratio: 0.99 })
      expect(await list.evaluate((el) => el.scrollTop)).toBe(offset)
      await article.press('ArrowLeft')
      await expect(rows.nth(1)).toBeFocused()
    }
    await list.evaluate((el) => (el.scrollTop = el.scrollHeight))
    await expect(rows.last()).toBeInViewport()
    await expect(rows.first()).not.toBeInViewport()
    await expect(article).toHaveAttribute('data-package', 'peak-19')
    await expect(article).toBeInViewport({ ratio: 0.99 })
    await expect(back).toBeInViewport({ ratio: 0.99 })
    await rows.last().click()
    await rows.last().press('Home')
    await expect(rows.first()).toBeInViewport()
    await expect(article).toHaveAttribute('data-package', 'peak-20')
    await rows.first().press('End')
    await expect(rows.last()).toBeInViewport()
    await expect(article).toContainText('默认材质包')
    for (const query of ['远山', 'peak-19']) {
      await search.fill(query)
      await expect(rows).toHaveCount(1)
      await expect(rows.first()).toHaveAttribute('data-id', 'peak-19')
    }
    await search.clear()
    await expect(rows).toHaveCount(21)
    await expect(rows.first()).toHaveAttribute('aria-selected', 'true')
    await expect(article).toHaveAttribute('data-package', 'peak-20')
  }
  await back.click()
  await expect(page.locator('.resume')).toBeVisible()
  expect(await stored()).toBe(original)
})
