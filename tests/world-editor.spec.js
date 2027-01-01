import { test, expect } from '@playwright/test'
import { readFile } from 'node:fs/promises'
import { cvpack } from '../scripts/cvpack-fixture.mjs'
import { openPause, openWorldList, selectWorld, start } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})

for (const locale of ['en-US', 'fr-FR']) {
  test('world configuration and creation share tabs ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    const en = locale === 'en-US'
    await page.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
    await page.goto('./')
    await openWorldList(page)
    const button = (name) => page.getByRole('button', { name, exact: true })
    await button(en ? 'Create world' : '新建世界').click()
    const tabs = page.getByRole('tab')
    const labels = en
      ? ['General', 'Mod settings', 'Resource pack settings']
      : ['基础设置', '模组设置', '资源包设置']
    const first = tabs.first()
    await expect(tabs).toHaveText(labels)
    await expect(first).toHaveAttribute('aria-selected', 'true')
    await page.getByLabel(en ? 'World name' : '世界名称').fill('River')
    await page.getByLabel(en ? 'Seed' : '种子').fill('hello')
    await page.getByLabel(en ? 'Start at night' : '从夜晚开始').check()
    await first.press('ArrowRight')
    const mods = tabs.nth(1)
    await expect(mods).toHaveAttribute('aria-selected', 'true')
    await mods.press('ArrowRight')
    await expect(tabs.nth(2)).toHaveAttribute('aria-selected', 'true')
    await first.click()
    await expect(page.getByLabel(en ? 'Start at night' : '从夜晚开始')).toBeChecked()
    await button(en ? 'Create' : '创建').click()
    await selectWorld(page, 'River')
    await button(en ? 'Edit world' : '编辑世界').click()
    await expect(button(en ? 'Export world' : '导出世界')).toBeVisible()
    if (!en) await page.screenshot({ path: 'dist/p19/world-management.png' })
    await button(en ? 'World configuration' : '世界配置').click()
    await expect(tabs).toHaveText(labels)
    await expect(page.getByLabel(en ? 'Seed' : '种子')).toHaveValue('11831194018420276491')
    await expect(page.getByLabel(en ? 'Seed' : '种子')).not.toBeEditable()
    await expect(page.getByLabel(en ? 'Start at night' : '从夜晚开始')).toHaveCount(0)
    if (!en) await page.screenshot({ path: 'dist/p19/world-editor.png' })
    await page.getByLabel(en ? 'World name' : '世界名称').fill('Discard')
    await button(en ? 'Cancel' : '取消').click()
    await expect(page.getByRole('listitem')).toContainText('River')
    await page.close()
  })
}

test('world edits convert saved characters and preserve snapshots across mode changes', async ({
  page,
}) => {
  test.setTimeout(180000)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const quit = async () => {
    await openPause(page)
    await page.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(page.locator('.home')).toBeVisible()
  }
  await start(page)
  await quit()
  for (const [mode, title] of [
    ['survival', '生存'],
    ['creative', '创造'],
    ['survival', '生存'],
  ]) {
    await selectWorld(page)
    await button('编辑世界').click()
    await button('世界配置').click()
    await page.getByLabel('世界名称').fill('Renamed')
    await page.getByLabel('模式').selectOption(mode)
    await button('完成').click()
    await expect(page.getByRole('listitem')).toContainText('Renamed')
    await expect(page.getByRole('listitem')).toContainText(title)
    await button('编辑世界').click()
    await expect(page.getByRole('dialog').locator('time')).toHaveCount(2)
    await page.getByRole('dialog').locator('[data-back]').click()
    await button('进入').click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await quit()
    await page.reload()
  }
})

test('world shader settings reach WebGPU on creation, reopen and disable', async ({ page }) => {
  test.setTimeout(90000)
  await page.setViewportSize({ width: 960, height: 640 })
  await page.addInitScript(() => {
    const create = globalThis.GPUDevice.prototype.createRenderPipeline
    globalThis.GPUDevice.prototype.createRenderPipeline = function (descriptor) {
      if (descriptor.label === 'bloom')
        globalThis.bloomStrength = descriptor.fragment.constants.strength
      return create.call(this, descriptor)
    }
  })
  const button = (name) => page.getByRole('button', { name, exact: true })
  const tab = (name) => page.getByRole('tab', { name, exact: true })
  const slider = page.getByRole('slider', { name: '辉光强度' })
  const canvas = page.locator('canvas[data-bloom]')
  const check = async (strength) => {
    await expect(canvas).toHaveAttribute('data-bloom', String(strength), { timeout: 20000 })
    expect(await page.evaluate(() => globalThis.bloomStrength)).toBe(strength)
  }
  await page.goto('./')
  await button('选项…').click()
  await button('材质包').click()
  await page.locator('.pack-manager input[type=file]').setInputFiles({
    name: 'glow.cvpack',
    mimeType: 'application/octet-stream',
    buffer: cvpack({
      'manifest.cv.json': JSON.stringify({
        format: 1,
        id: 'glow',
        name: 'Glow',
        version: [1, 0, 0],
        type: ['resource'],
        resources: ['shader'],
        icon: 'assets/icon.png',
        short_desc: 'Glow',
        config: 'ui/config.json',
      }),
      'assets/icon.png': await readFile('game/builtin/trail/icon.png'),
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
            label: { 'zh-CN': '辉光强度', 'en-US': 'Bloom strength' },
            default: 35,
            min: 0,
            max: 100,
          },
        ],
      }),
    }),
  })
  await expect(page.locator('.pack-details')).toContainText('Glow')
  await button('完成').click()
  await button('完成').click()
  await openWorldList(page)
  await button('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await tab('资源包设置').click()
  await expect(tab('Glow')).toHaveCount(0)
  await page.locator('[data-package=glow] [data-action=add]').click()
  const configuredTabs = ['基础设置', '模组设置', '资源包设置', 'Glow']
  await expect(page.getByRole('tab')).toHaveText(configuredTabs)
  await tab('资源包设置').press('ArrowRight')
  await expect(tab('Glow')).toBeFocused()
  await slider.press('ArrowRight')
  await button('创建').click()
  await check(0.36)
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.home')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await button('编辑世界').click()
  await button('世界配置').click()
  await expect(page.getByRole('tab')).toHaveText(configuredTabs)
  await tab('Glow').click()
  await expect(slider).toHaveValue('36')
  await slider.press('End')
  await button('完成').click()
  await button('进入').click()
  await check(1)
  await openPause(page)
  await button('世界设置').click()
  const glow = page.locator('.readonly-packs [data-package="glow"]')
  await expect(glow).toContainText('辉光强度')
  await expect(glow.locator('dd')).toHaveText('100')
  await expect(glow.locator('input,select,button')).toHaveCount(0)
  await page.getByRole('dialog').locator('[data-back]').click()
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await selectWorld(page)
  await button('编辑世界').click()
  await button('世界配置').click()
  await tab('资源包设置').click()
  await page.locator('[data-package=glow] [data-action=remove]').click()
  await expect(tab('Glow')).toHaveCount(0)
  await button('完成').click()
  await button('进入').click()
  await expect(canvas).toHaveAttribute('data-bloom', '0', { timeout: 20000 })
})
