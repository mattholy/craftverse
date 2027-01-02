import { mockDist } from '../scripts/github-fixture.mjs'
import { test, expect } from '@playwright/test'
import { openPause, start, selectWorld, openWorldList } from './play-helpers.js'

test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
async function settings(page) {
  await page.getByRole('button', { name: '选项…', exact: true }).click()
}
async function done(page) {
  await page.getByRole('button', { name: '完成', exact: true }).click()
  await page.getByRole('button', { name: '完成', exact: true }).click()
  await expect(page.getByRole('button', { name: '单人游戏' })).toBeVisible()
}
async function exit(page) {
  await page.keyboard.press('Escape')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
}
async function enter(page) {
  await selectWorld(page)
  await page.getByRole('button', { name: '进入', exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
}
test('theme persists, stays out of host prompts and can be removed', async ({ page }) => {
  await page.goto('./')
  await settings(page)
  await page.getByText('界面与声音').click()
  const theme = page.getByLabel('游戏界面主题')
  await theme.selectOption('pine')
  await done(page)
  await start(page)
  await expect(page.locator('.hotbar')).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('background-color', 'rgb(16, 44, 42)')
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '6px')
  await expect(page.locator('.grid h3')).toHaveCSS('color', 'rgb(182, 251, 194)')
  await page.screenshot({ path: 'dist/ui/pine.png' })
  await page.keyboard.press('Escape')
  await expect(session).not.toHaveAttribute('data-theme', 'pine')
  await expect(session).toHaveCSS('--cv-surface', '')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  await page.getByText('界面与声音').click()
  await expect(theme).toHaveValue('pine')
  await theme.selectOption('default')
  await done(page)
  await enter(page)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(page.locator('.backpack .cell').nth(1)).toHaveCSS('border-radius', '0px')
  await exit(page)
})

test('bundled SDK panels bind live slots, isolate protected screens and restore the official layout', async ({
  page,
}) => {
  await page.setViewportSize({ width: 1440, height: 940 })
  test.setTimeout(90000)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const choices = page.getByRole('tab', { name: '模组设置', exact: true })
  const welcome = page.locator('[data-panel="trail:panel:welcome"]')
  const trail = page.locator('.world-content [data-package=trail]')
  await page.goto('./')
  await openWorldList(page)
  await button('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await choices.click()
  await trail.locator('[data-action=add]').click()
  await button('创建').click()
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(welcome).toHaveCount(0)
  await page.getByRole('button', { name: /角色管理/ }).click()
  await expect(welcome).toHaveCount(0)
  await page.reload()
  await enter(page)
  const meter = page.locator('[data-panel="trail:panel:meter"] progress')
  await expect(meter).toHaveAttribute('value', '19')
  await expect(meter).toHaveAccessibleName('背包占用')
  await page.screenshot({ path: 'dist/ui/hud.png' })
  await page.keyboard.press('F1')
  await expect(meter).toHaveCount(0)
  await page.keyboard.press('F1')
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(meter).toHaveCount(0)
  const pack = page.locator('.backpack')
  const columns = () =>
    pack
      .locator('.cells')
      .evaluate((el) => globalThis.getComputedStyle(el).gridTemplateColumns.split(' ').length)
  await expect(pack).toHaveAttribute('data-panel', 'trail:panel:pack')
  expect(await columns()).toBe(5)
  await pack.locator('.cell').first().press('Shift+Enter')
  const help = page.locator('[data-panel="trail:panel:help"]')
  await help.getByRole('button').click()
  await expect(help).toContainText('快捷移动')
  await page.screenshot({ path: 'dist/ui/trail.png' })
  for (const [tag, packName, tip] of [
    ['en-US', 'Trail pack', 'Quick move'],
    ['ja-JP', '旅行背包', '快捷移动'],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(pack).toHaveAccessibleName(packName)
    await expect(help).toContainText(tip)
  }
  await page.keyboard.press('Escape')
  await expect(meter).toHaveAttribute('value', '19')
  await openPause(page)
  await page.locator('.world-settings').click()
  await expect(page.locator('.readonly-packs')).toContainText('行囊助手')
  await expect(page.locator('.readonly-packs article :is(input,select,button)')).toHaveCount(0)
  await page.getByRole('dialog').locator('[data-back]').click()
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(welcome).toHaveCount(0)
  await selectWorld(page)
  await button('编辑世界').click()
  await button('世界配置').click()
  await choices.click()
  await trail.locator('[data-action=remove]').click()
  await button('完成').click()
  await button('进入').click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await expect(meter).toHaveCount(0)
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  await expect(pack).toHaveAttribute('data-panel', 'craftverse:panel:backpack')
  expect(await columns()).toBe(9)
  await expect(page.locator('.backpack .cell').nth(9)).toHaveAccessibleName(/云杉原木 × 12/)
  await expect(help).toHaveCount(0)
  await exit(page)
})

test('manage local and GitHub packages, enable per world and clean up after uninstall', async ({
  page,
}) => {
  test.setTimeout(90000)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const mod = {
    'manifest.json': { format: 1, type: 'mod', id: 'birch', name: 'Birch', version: '1.0.2' },
    'ui/panels.json': {
      format: 1,
      panels: [
        {
          id: 'birch:panel:test',
          target: 'hud',
          title: 'title',
          children: [{ type: 'text', label: 'line' }],
        },
      ],
    },
    'localization/zh-CN.json': { title: '白桦', line: '测试面板' },
  }
  const theme = {
    'manifest.json': {
      format: 1,
      type: 'resource',
      id: 'lagoon',
      name: 'Lagoon',
      version: '1.2.0',
    },
    'ui/theme.json': { format: 1, tokens: { surface: '#102342' } },
  }
  const dialog = page.getByRole('dialog')
  const close = () => dialog.locator('[data-back]').click()
  const { cvpack } = await import('../scripts/cvpack-fixture.mjs')
  const { unpack } = await import('../shared/cvpack/archive.ts')
  const { readFile } = await import('node:fs/promises')
  const icon = await readFile('game/builtin/trail/icon.png')
  const documents = (data) => {
    const { 'manifest.json': m, ...docs } = data
    const result = {
      'manifest.cv.json': JSON.stringify({
        ...m,
        version: m.version.split('.').map(Number),
        type: [m.type],
        short_desc: m.name,
        icon: 'assets/icon.png',
        ...(m.type === 'resource' ? { resources: ['theme'] } : {}),
      }),
      'assets/icon.png': icon,
    }
    for (const [path, value] of Object.entries(docs))
      result[path === 'ui/theme.json' ? 'resources/' + path : path] = JSON.stringify(value)
    return result
  }
  const picker = page.locator('.pack-manager input[accept=".cvpack"]')
  const file = (data) =>
    picker.setInputFiles({
      name: 'pack.cvpack',
      mimeType: 'application/octet-stream',
      buffer: cvpack(documents(data)),
    })
  const requests = await mockDist(
    page,
    'example/theme',
    'lagoon',
    '1.2.0',
    cvpack(documents(theme)),
    '1.3.0',
  )
  await page.goto('./')
  await settings(page)
  await button('材质包').click()
  await expect(page.getByRole('combobox')).toHaveCount(0)
  await expect(picker).toHaveCount(1)
  await expect(page.locator('.pack-manager input[multiple]')).toHaveCount(0)
  await file({ ...theme, 'manifest.json': mod['manifest.json'] })
  await expect(page.getByRole('alert')).toContainText('不受支持')
  await file(mod)
  const stats = page.locator('.pack-stats')
  await expect(stats).toContainText('共 2 个模组')
  await expect(page.locator('.pack-details')).toContainText('Birch')
  await page.screenshot({ path: 'dist/ui/mods.png' })
  const search = page.getByRole('searchbox')
  await search.fill('trail')
  await expect(page.locator('.pack-rows button')).toHaveCount(1)
  await search.fill('absent')
  await expect(button('删除')).toBeDisabled()
  await search.fill('白桦')
  const checkDownload = async (name, expected) => {
    const download = page.waitForEvent('download')
    await button(name).click()
    const result = await download
    expect(result.suggestedFilename()).toBe(expected['manifest.json'].id + '.cvpack')
    expect(await unpack(await readFile(await result.path()))).toEqual({
      ...documents(expected),
      'assets/icon.png': icon.toString('base64'),
    })
  }
  await checkDownload('导出模组', mod)
  await button('完成').click()
  await button('材质包').click()
  const base = page.locator('.pack-rows button').last()
  await expect(base).toContainText('Craftverse 默认材质包')
  await expect(base).toHaveAttribute('aria-pressed', 'true')
  await expect(page.locator('.pack-details')).toContainText('资源映射')
  await expect(button('删除')).toBeDisabled()
  await expect(button('导出材质包')).toHaveCount(0)
  await page.screenshot({ path: 'dist/ui/default-pack.png' })
  await button('从 GitHub 安装').click()
  await dialog.getByRole('textbox').fill('https://github.com/example/theme')
  const release = dialog.getByRole('combobox')
  await expect(release).toHaveValue('1.3.0')
  await expect(release.locator('option')).toHaveCount(2)
  expect(requests).toHaveLength(2)
  // Latest exists on GitHub before the publishing workflow finishes.
  await dialog.getByRole('button', { name: '安装', exact: true }).click()
  await expect(dialog.getByRole('alert')).toContainText('dist')
  await expect(release).toHaveValue('1.3.0')
  await release.selectOption('1.2.0')
  await dialog.getByRole('button', { name: '安装', exact: true }).click()
  await expect(stats).toContainText('共 2 个材质包')
  expect(requests.slice(2)).toEqual([
    'releases/tags/v1.3.0',
    'contents/index.json?ref=dist',
    'releases/tags/v1.2.0',
    'contents/index.json?ref=dist',
    'contents/lagoon-1.2.0.cvpack?ref=dist',
  ])
  await expect(page.locator('.pack-details')).toContainText('Lagoon')
  await expect(page.locator('.pack-rows button').first()).toContainText('Lagoon')
  await expect(base).toContainText('Craftverse 默认材质包')
  await checkDownload('导出材质包', theme)
  await file({
    'manifest.json': { ...theme['manifest.json'], id: 'clay', name: 'Clay' },
    'ui/theme.json': { format: 1, tokens: { surface: '#473725' } },
  })
  await expect(page.locator('.pack-details')).toContainText('Clay')
  await page.screenshot({ path: 'dist/ui/textures.png' })
  await done(page)
  const hud = page.locator('[data-panel="birch:panel:test"]')
  for (const i of [1, 2]) {
    await openWorldList(page)
    await button('新建世界').click()
    await page.getByLabel('种子').fill('42')
    await page.getByRole('tab', { name: '模组设置', exact: true }).click()
    const birch = page.locator('[data-package=birch] [data-action=add]')
    await expect(birch).toBeVisible()
    if (i === 1) await birch.click()
    await page.getByRole('tab', { name: '资源包设置', exact: true }).click()
    const lagoon = page.locator('[data-package=lagoon] [data-action=add]')
    await expect(lagoon).toBeVisible()
    const builtin = page.locator('.world-content [data-builtin]')
    await expect(builtin).toContainText('Craftverse 默认材质包')
    await expect(builtin.locator('button,select,input')).toHaveCount(0)
    if (i === 1) {
      await lagoon.click()
      await page.locator('[data-package=clay] [data-action=add]').click()
      const active = page.locator('[data-side=active] [data-package]')
      await expect(active.first()).toHaveAttribute('data-package', 'clay')
      await page.locator('[data-package=lagoon] [data-action=up]').click()
      await expect(active.first()).toHaveAttribute('data-package', 'lagoon')
      await expect(active.first().locator('[data-action=up]')).toBeDisabled()
      await expect(active.last().locator('[data-action=down]')).toBeDisabled()
      await page.screenshot({ path: 'dist/ui/world-settings.png' })
    }
    await button('创建').click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    if (i === 1) {
      await expect(hud).toContainText('测试面板')
      await expect(page.locator('.hotbar')).toHaveAttribute('data-theme', 'lagoon')
    } else {
      await expect(hud).toHaveCount(0)
      await expect(page.locator('.hotbar')).not.toHaveAttribute('data-theme', 'lagoon')
    }
    await openPause(page)
    await page.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(button('单人游戏')).toBeVisible()
  }
  await page.reload()
  await selectWorld(page, '新世界')
  await expect(button('进入')).toBeEnabled()
  await page.screenshot({ path: 'dist/ui/worlds.png' })
  const order = page.locator('[data-side=active] [data-package]')
  const editResources = async () => {
    await button('编辑世界').click()
    await button('世界配置').click()
    await page.getByRole('tab', { name: '资源包设置', exact: true }).click()
    await expect(order.first()).toHaveAttribute('data-package', 'lagoon')
    await order.first().locator('[data-action=down]').click()
    await expect(order.first()).toHaveAttribute('data-package', 'clay')
  }
  await editResources()
  await button('取消').click()
  await editResources()
  await button('完成').click()
  await button('进入').click()
  await expect(hud).toBeVisible({ timeout: 20000 })
  await expect(page.locator('.hotbar')).toHaveAttribute('data-theme', 'clay')
  await openPause(page)
  await button('设置').click()
  for (const [name, id] of [
    ['模组', 'birch'],
    ['材质包', 'lagoon'],
  ]) {
    await button(name).click()
    const details = page.locator('.readonly-packs article')
    await page.locator(`.readonly-packs [data-id="${id}"]`).click()
    await expect(details).toHaveAttribute('data-package', id)
    await expect(
      page.locator('.readonly-packs article :is(input,select,button), .pack-manager'),
    ).toHaveCount(0)
    await button('完成').click()
  }
  await button('完成').click()
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await settings(page)
  for (const [name, label] of [
    ['模组', '白桦'],
    ['材质包', 'clay'],
    ['材质包', 'lagoon'],
  ]) {
    await button(name).click()
    await search.fill(label)
    await expect(stats).toContainText('已在 1 个世界中启用')
    await button('删除').click()
    await close()
    await button('删除').click()
    await button('确认删除').click()
    await expect(button('删除')).toBeDisabled()
    await button('完成').click()
  }
  await button('完成').click()
  await selectWorld(page, '新世界')
  await button('进入').click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await expect(hud).toHaveCount(0)
  await expect(page.locator('.hotbar')).not.toHaveAttribute('data-theme', 'lagoon')
})

test('install, configure, use and remove an independently built backpack', async ({ page }) => {
  test.skip(!process.env.CV_BACKPACK, 'Pass the external SDK .cvpack via CV_BACKPACK')
  test.setTimeout(120000)
  const { unpack } = await import('../shared/cvpack/archive.ts')
  const { readFile } = await import('node:fs/promises')
  const read = async (path) => JSON.parse((await unpack(await readFile(path)))['manifest.cv.json'])
  const github = process.env.CV_BACKPACK_GITHUB_LIVE === '1'
  if (!github)
    await page
      .context()
      .route('https://api.github.com/repos/mattholy/craftverse-mod-backpack/**', (route) =>
        route.abort(),
      )
  const header = await read(process.env.CV_BACKPACK)
  const version = header.version.join('.')
  const previous = process.env.CV_BACKPACK_PREVIOUS
    ? (await read(process.env.CV_BACKPACK_PREVIOUS)).version.join('.')
    : undefined
  const language = (tag) =>
    page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
  const button = (name) => page.getByRole('button', { name, exact: true })
  const tab = (name) => page.getByRole('tab', { name, exact: true })
  const inventory = page.locator(
    '[data-ui="backpack:ui:backpack"][data-panel="backpack:panel:storage"]',
  )
  const meter = page.locator('[data-ui="backpack:ui:backpack"] progress')
  const openInventory = async () => {
    await page.keyboard.press('e')
    await page.locator('.personal-tab').click()
  }
  await page.goto('./')
  await settings(page)
  await button('模组').click()
  const input = page.locator('.pack-manager input[type=file]')
  const selected = page.locator('.pack-row[aria-pressed=true]')
  if (previous) {
    await input.setInputFiles(process.env.CV_BACKPACK_PREVIOUS)
    await expect(selected).toContainText(previous)
  }
  if (github) {
    await button('从 GitHub 安装').click()
    const dialog = page.getByRole('dialog')
    await dialog.getByRole('textbox').fill(header.repo)
    const versions = dialog.getByRole('combobox')
    await expect(versions).toBeVisible({ timeout: 30000 })
    await versions.selectOption(version)
    const response = page.waitForResponse((r) =>
      r.url().endsWith('/contents/backpack-' + version + '.cvpack?ref=dist'),
    )
    await dialog.getByRole('button', { name: '安装', exact: true }).click()
    expect((await response).ok()).toBe(true)
  } else await input.setInputFiles(process.env.CV_BACKPACK)
  await expect(selected).toContainText(version)
  if (github) {
    const download = page.waitForEvent('download')
    await button('导出模组').click()
    expect(await unpack(await readFile(await (await download).path()))).toEqual(
      await unpack(await readFile(process.env.CV_BACKPACK)),
    )
  }
  if (header.default_locale && typeof header.name === 'object') {
    for (const tag of ['en-US', 'zh-CN']) {
      await language(tag)
      await expect(selected.locator('strong')).toHaveText(header.name[tag])
      await expect(
        page.locator('.pack-details').getByRole('heading', { name: header.name[tag], exact: true }),
      ).toHaveCount(1)
      await expect(selected.locator('.summary')).toHaveText(header.short_desc[tag])
      await expect(page.locator('.pack-details')).toContainText(
        tag === 'en-US' ? 'Install and play' : '安装和使用',
      )
      await page.screenshot({ path: 'dist/p19-selection/manager-' + tag + '.png' })
    }
  }
  await expect(page.locator('.pack-details')).toContainText('backpack:ui:backpack')
  await expect(page.locator('.pack-row[aria-pressed=true] img')).toHaveJSProperty(
    'naturalWidth',
    96,
  )
  await expect(page.locator('.pack-details pre code')).toContainText('cvpack.py')
  await page.screenshot({ path: 'dist/p19/manager.png' })
  await done(page)
  await openWorldList(page)
  await button('新建世界').click()
  await page.getByLabel('种子').fill('42')
  await tab('模组设置').click()
  const choice = page.locator('[data-kind="mods"] [data-package="backpack"]')
  if (previous) {
    const select = choice.locator('select')
    await expect(select).toHaveValue(version)
    await select.selectOption(previous)
    await expect(select).toHaveValue(previous)
    await select.selectOption(version)
  }
  await choice.locator('[data-action=add]').click()
  await page.screenshot({ path: 'dist/p19-selection/transfer-mods.png' })
  await expect(page.getByRole('tab')).toHaveText(['基础设置', '模组设置', '资源包设置', '随行背包'])
  await tab('随行背包').click()
  await page.getByRole('slider', { name: '每行格数' }).press('ArrowRight')
  await page.screenshot({ path: 'dist/p19/config.png' })
  await button('创建').click()
  await expect(meter).toBeVisible({ timeout: 20000 })
  if (header.default_locale) {
    await language('en-US')
    await expect(meter).toHaveAccessibleName('Slots used')
    await language('zh-CN')
    await expect(meter).toHaveAccessibleName('已用格数')
  }
  await openPause(page)
  await button('世界设置').click()
  const readOnly = page.locator('.readonly-packs [data-package="backpack"]')
  await expect(readOnly).toContainText('随行背包')
  await expect(readOnly).toContainText(version)
  await expect(readOnly.locator('dt')).toHaveText(['每行格数', '显示背包容量'])
  await expect(readOnly.locator('dd')).toHaveText(['7', '已启用'])
  await expect(readOnly.locator('input,select,button')).toHaveCount(0)
  await page.screenshot({ path: 'dist/p19-selection/backpack-paused.png' })
  // Another tab's global manager must not remove the binding under this session.
  const other = await page.context().newPage()
  await other.goto('./')
  await settings(other)
  await other.getByRole('button', { name: '模组', exact: true }).click()
  await other.getByRole('searchbox').fill('backpack')
  await other.getByRole('button', { name: '删除', exact: true }).click()
  await other.getByRole('button', { name: '确认删除' }).click()
  await expect(other.getByRole('dialog').getByRole('alert')).toContainText('其他标签页')
  await other.close()
  await page.bringToFront()
  await expect(readOnly.locator('dd')).toHaveText(['7', '已启用'])
  await page.getByRole('dialog').locator('[data-back]').click()
  await button('继续').click()
  await openInventory()
  await expect(inventory).toBeVisible()
  const columns = () =>
    inventory
      .locator('.cells')
      .evaluate((el) => globalThis.getComputedStyle(el).gridTemplateColumns.split(' ').length)
  expect(await columns()).toBe(7)
  await inventory.locator('.cell').first().press('Shift+Enter')
  await exit(page)
  await page.reload()
  await enter(page)
  await openInventory()
  expect(await columns()).toBe(7)
  await expect(inventory.locator('.cell').nth(9)).toHaveAccessibleName(/云杉原木 × 12/)
  await page.screenshot({ path: 'dist/p19/backpack.png' })
  await exit(page)
  await settings(page)
  await button('模组').click()
  await page.getByRole('searchbox').fill('backpack')
  await button('删除').click()
  await button('确认删除').click()
  await expect(button('删除')).toBeDisabled()
  await done(page)
  await enter(page)
  await expect(meter).toHaveCount(0)
  await openInventory()
  await expect(page.locator('.backpack')).toHaveAttribute('data-panel', 'craftverse:panel:backpack')
  await expect(page.locator('.backpack .cell').nth(9)).toHaveAccessibleName(/云杉原木 × 12/)
})

test('main menu checks a mixed package once and uninstalls both views together', async ({
  page,
}) => {
  const { cvpack } = await import('../scripts/cvpack-fixture.mjs')
  const { readFile } = await import('node:fs/promises')
  const icon = await readFile('game/builtin/trail/icon.png')
  const button = (name) => page.getByRole('button', { name, exact: true })
  const payload = (version) =>
    cvpack({
      'manifest.cv.json': JSON.stringify({
        format: 1,
        id: 'river-1',
        name: 'River',
        version: [1, 0, version],
        type: ['resource', 'mod'],
        resources: ['theme'],
        icon: 'assets/icon.png',
        short_desc: 'River',
        permission: ['open'],
        repo: 'https://github.com/example/river',
      }),
      'assets/icon.png': icon,
      'ui/panels.json': JSON.stringify({
        format: 1,
        id: 'river-1:ui:pack',
        panels: [
          {
            id: 'river-1:panel:menu',
            title: 'title',
            target: 'menu',
            children: [{ type: 'text', label: 'title' }],
          },
        ],
      }),
      'localization/zh-CN.json': JSON.stringify({ title: 'River' }),
      'resources/ui/theme.json': JSON.stringify({ format: 1, tokens: { surface: '#102342' } }),
    })
  const update = payload(2)
  const requests = await mockDist(page, 'example/river', 'river-1', '1.0.2', update)
  const checks = () => requests.filter((p) => p === 'releases/latest').length
  test.setTimeout(60000)
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'gpu', { value: undefined })
    globalThis.events = []
    globalThis.addEventListener('cv-pack-lifecycle', ({ detail }) => globalThis.events.push(detail))
  })
  const events = () => page.evaluate(() => globalThis.events)
  await page.goto('./')
  await settings(page)
  await button('模组').click()
  await page.locator('.pack-manager input[type=file]').setInputFiles({
    name: 'river.cvpack',
    mimeType: 'application/octet-stream',
    buffer: payload(1),
  })
  await expect(page.locator('.pack-details')).toContainText('river-1:permission:open')
  expect(checks()).toBe(0)
  await expect(page.locator('.auto-check')).toHaveCount(0)
  await expect(button('检查更新')).toHaveCount(0)
  await done(page)
  const badge = page.locator('.options-link .update-count')
  await expect(badge).toHaveText('1')
  expect(checks()).toBe(1)
  await page.reload()
  await expect(badge).toHaveText('1')
  await expect(button('选项…')).toHaveAccessibleDescription('有 1 个包可更新')
  await page.screenshot({ path: 'dist/p19-selection/main-updates.png' })
  await settings(page)
  await button('模组').click()
  await expect(page.locator('.pack-row .badge')).toBeVisible()
  await button('完成').click()
  await button('材质包').click()
  const rows = page.locator('.pack-row').filter({ hasText: 'River' })
  await expect(rows).toHaveCount(1)
  await expect(rows.locator('.badge')).toBeVisible()
  expect(checks()).toBe(2)
  await rows.first().click()
  await page.locator('.pack-footer button').filter({ hasText: '1.0.2' }).click()
  await expect(rows).toHaveCount(2)
  await expect(rows.locator('.badge')).toHaveCount(0)
  await done(page)
  await expect.poll(checks).toBe(3)
  expect(requests.filter((p) => p.endsWith('.cvpack?ref=dist'))).toHaveLength(2)
  await expect(badge).toHaveCount(0)
  await openWorldList(page)
  await button('新建世界').click()
  const choices = page.getByRole('tab', { name: '模组设置', exact: true })
  const resources = page.getByRole('tab', { name: '资源包设置', exact: true })
  const mod = page.locator('[data-kind="mods"] [data-package="river-1"]')
  const theme = page.locator('[data-kind="textures"] [data-package="river-1"]')
  await choices.click()
  await expect(mod.locator('select')).toHaveValue('1.0.2')
  await mod.locator('select').selectOption('1.0.1')
  await mod.locator('[data-action=add]').click()
  await resources.click()
  await expect(theme.locator('select')).toHaveValue('1.0.1')
  await theme.locator('[data-action=add]').click()
  await page.screenshot({ path: 'dist/p19-selection/versions.png' })
  expect(await events()).toEqual([])
  await button('创建').click()
  await expect(page.getByRole('listitem')).toBeVisible()
  const initial = await events()
  const world = initial[0].world
  const common = { id: 'river-1', world }
  expect(initial).toEqual(
    ['mod', 'resource'].map((kind) => ({ ...common, kind, event: 'on_init', version: '1.0.1' })),
  )
  async function edit() {
    await selectWorld(page)
    await button('编辑世界').click()
    await button('世界配置').click()
    await choices.click()
  }
  await edit()
  await mod.locator('[data-action=remove]').click()
  await resources.click()
  await theme.locator('select').selectOption('1.0.2')
  await button('取消').click()
  await edit()
  await expect(mod.locator('[data-action=remove]')).toBeVisible()
  await expect(mod.locator('select')).toHaveValue('1.0.1')
  await mod.locator('[data-action=remove]').click()
  await mod.locator('[data-action=add]').click()
  await button('完成').click()
  await edit()
  await resources.click()
  await theme.locator('select').selectOption('1.0.2')
  await choices.click()
  await expect(mod.locator('select')).toHaveValue('1.0.2')
  await expect(mod.locator('[data-action=remove]')).toBeVisible()
  expect(await events()).toEqual(initial)
  await button('完成').click()
  await edit()
  const updated = await events()
  expect(updated).toEqual([
    ...initial,
    ...['mod', 'resource'].map((kind) => ({
      ...common,
      kind,
      event: 'on_update',
      previous: '1.0.1',
      version: '1.0.2',
    })),
  ])
  await mod.locator('[data-action=remove]').click()
  expect(await events()).toEqual(updated)
  await button('完成').click()
  await expect(page.getByRole('listitem')).toBeVisible()
  const removed = (kind) => ({ ...common, kind, event: 'on_uninstall', version: '1.0.2' })
  expect(await events()).toEqual([...updated, removed('mod')])
  await button('返回').click()
  await settings(page)
  await button('材质包').click()
  await rows.first().click()
  await button('删除').click()
  await page.getByRole('dialog').getByRole('button', { name: /删除/ }).click()
  await expect(rows).toHaveCount(0)
  expect(await events()).toEqual([...updated, removed('mod'), removed('resource')])
  await button('完成').click()
  await button('模组').click()
  await expect(rows).toHaveCount(0)
})
