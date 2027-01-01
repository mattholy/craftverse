import { openPause, ensureCharacter, openWorldList, selectWorld } from './play-helpers.js'
import { test, expect } from '@playwright/test'
test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })
for (const [locale, empty, retry] of [
  ['zh-CN', '还没有本地世界', '重新检测'],
  ['en-US', 'No local worlds', 'Check again'],
  ['fr-FR', '还没有本地世界', '重新检测'],
]) {
  test('empty list and GPU recovery ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    await page.addInitScript(() =>
      Object.defineProperty(navigator, 'gpu', { value: undefined, configurable: true }),
    )
    await page.goto('./')
    await openWorldList(page)
    await expect(page.locator('.current-character')).toHaveText('River')
    await expect(page.locator('.current-character .skin-preview')).toBeVisible()
    await expect(page.getByRole('searchbox')).toHaveAttribute(
      'placeholder',
      locale === 'en-US' ? 'Search by world name' : '搜索世界名称',
    )
    await expect(page.locator('.shelf')).toContainText(empty)
    const check = page.getByRole('button', { name: retry })
    await expect(check).toBeVisible()
    await page.evaluate(() => delete navigator.gpu)
    await check.click()
    await expect(check).toBeHidden()
    await expect(page.locator('.shelf a')).toHaveCount(0)
    await page.close()
  })
}
test('storage denial has an independent retry', async ({ page }) => {
  await page.goto('./')
  await ensureCharacter(page)
  await page.evaluate(() =>
    Object.defineProperty(globalThis.indexedDB, 'open', { value: undefined, configurable: true }),
  )
  await openWorldList(page)
  await expect(page.getByRole('button', { name: '重新读取' })).toBeVisible()
  await page.evaluate(() => delete globalThis.indexedDB.open)
  await page.getByRole('button', { name: '重新读取' }).click()
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
})
test('text seeds, normalized names and direct entry survive reloading', async ({ page }) => {
  test.setTimeout(60000)
  await page.goto('./')
  const create = page.getByRole('button', { name: '创建', exact: true })
  for (const [name, actual, seed] of [
    ['West', 'West', '18446744073709551615'],
    [' west ', 'west-2', 'hello'],
    ['Ｗest', 'Ｗest-3', '🌲'.repeat(127)],
  ]) {
    await openWorldList(page)
    await page.getByText('新建世界').click()
    await expect(page.getByRole('checkbox')).toHaveCount(1)
    await page.getByLabel('世界名称').fill(name)
    if (name !== actual) await expect(page.locator('fieldset')).toContainText(actual)
    await page.getByLabel('种子').fill('山'.repeat(128))
    await expect(create).toBeDisabled()
    await expect(page.getByRole('alert')).toContainText('127')
    await page.getByLabel('种子').fill(seed)
    await page.getByLabel('模式').selectOption('survival')
    await page.getByLabel('从夜晚开始').check()
    await create.click()
    await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
      timeout: 15000,
    })
    await openPause(page)
    await page.getByRole('button', { name: /返回主菜单/ }).click()
    await expect(page.locator('.home')).toBeVisible()
  }
  await page.reload()
  await openWorldList(page)
  const rows = page.getByRole('listitem')
  await expect(rows).toHaveCount(3)
  await expect(rows.filter({ has: page.getByText('West', { exact: true }) })).toContainText(
    '18446744073709551615',
  )
  await expect(rows.filter({ hasText: 'west-2' })).toContainText('11831194018420276491')
  await expect(rows.filter({ hasText: 'Ｗest-3' })).toContainText('生存')
})
test('keyboard creation waits for the adapter without reopening the list', async ({ page }) => {
  await page.goto('./')
  await page.evaluate(() => {
    const gpu = navigator.gpu
    Object.defineProperty(navigator, 'gpu', {
      configurable: true,
      value: {
        requestAdapter: () =>
          new Promise((resolve) => {
            globalThis.readyAdapter = () => {
              delete navigator.gpu
              resolve(gpu.requestAdapter())
            }
          }),
      },
    })
  })
  await openWorldList(page)
  await page.getByText('新建世界').click()
  const create = page.getByRole('button', { name: '创建', exact: true })
  await create.press('Enter')
  await expect(create).toBeDisabled()
  await expect(page.getByRole('searchbox')).toHaveCount(0)
  await page.evaluate(() => globalThis.readyAdapter())
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
})
test('two open forms reserve independent names at creation time', async ({ page, context }) => {
  await page.goto('./')
  await ensureCharacter(page)
  const other = await context.newPage()
  await Promise.all(
    [page, other].map(async (tab) => {
      await tab.addInitScript(() => Object.defineProperty(navigator, 'gpu', { value: undefined }))
      await tab.goto('./')
      await openWorldList(tab)
      await tab.getByText('新建世界').click()
      await tab.getByLabel('世界名称').fill('River')
    }),
  )
  await Promise.all(
    [page, other].map(async (tab) => {
      await tab.getByText('创建', { exact: true }).click()
      await expect(tab.getByRole('listitem').first()).toBeVisible()
    }),
  )
  await page.reload()
  await openWorldList(page)
  await expect(page.getByRole('listitem')).toHaveText([/^River[^-]/, /^River-2/])
  await other.close()
})
test('cancel a stalled resource then open, exit and reject a missing manifest', async ({
  page,
}) => {
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  let pending
  await page.route(
    '**/gpu_bg*.wasm',
    (route) => {
      pending = route
    },
    { times: 1 },
  )
  const enter = page.getByRole('button', { name: '进入' })
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('status')).toContainText('加载渲染资源')
  await expect.poll(() => !!pending).toBe(true)
  await page.getByText('取消').click()
  await pending.abort()
  await selectWorld(page)
  await expect(page.locator('.last-character')).toContainText('暂无记录')
  await enter.click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await openPause(page)
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await selectWorld(page)
  await expect(enter).toBeEnabled()
  await expect(page.locator('.last-character')).toContainText('上次角色：River')
  await expect(page.locator('canvas')).toHaveCount(1)
  await page.evaluate(async () => {
    const root = await navigator.storage.getDirectory()
    for await (const name of root.keys())
      if (name.startsWith('craftverse-')) await root.removeEntry(name)
  })
  await enter.click()
  await expect(page.getByRole('alert')).toContainText('无法打开世界')
  await page.keyboard.press('Escape')
  await openWorldList(page)
  await expect(page.locator('.shelf')).toContainText('还没有本地世界')
  await expect(enter).toBeDisabled()
})
for (const [locale, options, input, style, label] of [
  ['en-US', 'Options…', 'Controls', 'Controller icons', 'Auto (Xbox)'],
  ['fr-FR', '选项…', '键鼠与手柄', '手柄图标风格', '自动（Xbox）'],
]) {
  test('controller icon preferences in ' + locale, async ({ browser, baseURL }) => {
    const page = await browser.newPage({ locale, baseURL })
    await page.goto('./')
    await page.getByRole('button', { name: options }).click()
    await page.getByRole('button', { name: input, exact: true }).click()
    await expect(page.getByLabel(style).locator('option:checked')).toHaveText(label)
    await page.close()
  })
}

test('controller icons follow the active device and respect saved overrides', async ({ page }) => {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'getGamepads', {
      value: () =>
        (globalThis.ids ?? []).map((id, index) => ({
          id,
          index,
          connected: true,
          mapping: 'standard',
          axes: [0, 0, index === globalThis.moving ? 0.8 : 0.02, 0],
          buttons: Array.from({ length: 16 }, () => ({ pressed: false })),
        })),
    })
  })
  const devices = (ids, moving = -1) =>
    page.evaluate(
      ([ids, moving]) => {
        globalThis.ids = ids
        globalThis.moving = moving
      },
      [ids, moving],
    )
  const open = async () => {
    await page.getByText('选项…').click()
    await page.getByText('键鼠与手柄').click()
  }
  const style = page.getByLabel('手柄图标风格')
  const glyph = (name) =>
    page.getByRole('combobox', { name, exact: true }).locator('..').locator('kbd')
  const jump = glyph('跳跃与上升')
  const dig = glyph('破坏')
  const pair = ['DualSense Wireless Controller', 'Pro Controller (Vendor: 057e Product: 2009)']
  await page.goto('./')
  await ensureCharacter(page)
  await open()
  await expect(style).toHaveValue('auto')
  await expect(jump).toHaveAttribute('data-pad', 'xbox')
  await devices(pair)
  await expect(jump).toHaveText('×')
  await expect(dig).toHaveText('R2')
  await page.getByLabel('手柄背包').scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'dist/ui/pad-playstation.png' })
  await devices(pair, 1)
  await expect(jump).toHaveText('B')
  await expect(dig).toHaveText('ZR')
  await devices(pair)
  await expect(style.locator('option:checked')).toHaveText('自动（Nintendo Switch）')
  await expect(glyph('手柄背包')).toHaveText('X')
  await expect(glyph('合成与目录')).toHaveText('Y')
  await page.screenshot({ path: 'dist/ui/pad-switch.png' })
  await devices(pair, 0)
  await expect(jump).toHaveText('×')
  await devices([])
  await expect(jump).toHaveText('A')
  await devices(['Wireless Controller'])
  await expect(dig).toHaveText('RT')
  await style.selectOption('playstation')
  await expect(jump).toHaveText('×')
  await style.selectOption('xbox')
  await expect(jump).toHaveText('A')
  await style.selectOption('switch')
  await devices(pair)
  await page.getByLabel('手柄确认键').selectOption('1')
  await page.getByLabel('交换左右扳机').check()
  await expect(jump).toHaveText('B')
  await expect(dig).toHaveText('ZL')
  await page.reload()
  await devices(pair, 0)
  await expect(page.locator('.key-guide kbd')).toHaveText(['A', 'B'])
  await open()
  await expect(style).toHaveValue('switch')
  await expect(dig).toHaveText('ZL')
  await style.selectOption('auto')
  await expect(jump).toHaveText('×')
  await expect(dig).toHaveText('L2')
  await expect(page.getByLabel('手柄确认键')).toHaveValue('1')
})

test('persistent settings and controller-only creation, entry, pause and exit', async ({
  page,
}) => {
  await page.addInitScript(() => {
    globalThis.key = -1
    Object.defineProperty(navigator, 'getGamepads', {
      value: () =>
        globalThis.key === -2
          ? []
          : [
              {
                connected: true,
                index: 0,
                mapping: 'standard',
                axes: [globalThis.stick ?? 0, 0],
                buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === globalThis.key })),
              },
            ],
    })
  })
  const press = async (key) =>
    page.evaluate(async (k) => {
      const frame = () =>
        new Promise((resolve) =>
          globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(resolve)),
        )
      globalThis.key = k
      await frame()
      globalThis.key = -1
      await frame()
    }, key)
  await page.goto('./')
  await ensureCharacter(page)
  await page.getByText('选项…').click()
  await page.getByText('键鼠与手柄').click()
  await page.getByLabel('前进').selectOption('KeyI')
  await expect(page.locator('.bindings kbd[data-key="I"]')).toBeVisible()
  await expect(page.locator('.mouse-pair svg')).toHaveCount(2)
  await page.screenshot({ path: 'dist/ui/key-settings.png' })
  await page.getByLabel('前进').click()
  await expect(page.locator('select:open')).toHaveCount(1)
  await page.keyboard.press('Escape')
  await page.getByLabel('手柄确认键').selectOption('1')
  const jump = page.getByLabel('跳跃与上升')
  const inventory = page.getByLabel('手柄背包')
  await jump.selectOption('3')
  await expect(inventory).toHaveValue('0')
  await expect(inventory.locator('..').locator('kbd')).toHaveText('A')
  await page.getByLabel('疾跑').selectOption('12')
  await page.getByLabel('手柄背包').scrollIntoViewIfNeeded()
  await page.screenshot({ path: 'dist/ui/pad-settings.png' })
  await page.getByLabel('摇杆死区').fill('30')

  await page.getByLabel('灵敏度').fill('175')
  await expect(page.getByText('保存')).toHaveCount(0)
  await page.reload()
  await page.getByText('选项…').click()
  await page.getByText('键鼠与手柄').click()
  await expect(page.getByLabel('前进')).toHaveValue('KeyI')
  await expect(page.getByLabel('摇杆死区')).toHaveValue('30')
  await expect(jump).toHaveValue('3')
  await expect(page.getByLabel('疾跑')).toHaveValue('12')

  await expect(page.getByLabel('灵敏度')).toHaveValue('175')
  await press(13)
  await expect(page.getByLabel('灵敏度')).toBeFocused()
  await press(0)
  await expect(page.getByRole('button', { name: '键鼠与手柄' })).toBeFocused()
  await press(0)
  await expect(page.locator('.key-guide .hint-row').filter({ hasText: '确认' })).toContainText('B')
  await press(1)
  await expect(page.getByText('新建世界')).toBeEnabled()
  await press(1)
  await expect(page.getByLabel('世界名称')).toBeVisible()
  await expect(page.getByText('创建', { exact: true })).toBeEnabled()
  await press(1)
  const session = page.locator('.session')
  await expect(session).toHaveAttribute('data-stage', 'playing', { timeout: 12000 })
  await page.evaluate(() => {
    globalThis.stick = 1
  })
  await press(-1)
  await press(9)
  await expect(session).toHaveAttribute('data-paused', 'true')
  await press(9)
  await expect(session).toHaveAttribute('data-paused', 'false')
  await page.evaluate(() => {
    globalThis.stick = 0
    globalThis.key = -2
    globalThis.dispatchEvent(new Event('gamepaddisconnected'))
  })
  await expect(session).toHaveAttribute('data-paused', 'true')
  await page.evaluate(() => {
    globalThis.key = -1
    globalThis.dispatchEvent(new Event('gamepadconnected'))
  })
  await press(-1)
  await press(13)
  await expect(page.getByRole('button', { name: '继续', exact: true })).toBeFocused()
  await press(12)
  await expect(page.getByRole('button', { name: /返回主菜单/ })).toBeFocused()
  await press(1)
  await expect(page.getByText('单人游戏')).toBeVisible()
  await page.keyboard.press('Tab')
  await expect(page.locator('footer')).toContainText('Enter')
})
test('title actions, options and unavailable commands stay on their own screens', async ({
  page,
}) => {
  await page.goto('./')
  const button = (name) => page.getByRole('button', { name, exact: true })
  await expect(page.locator('.home')).not.toContainText(
    /Realms|环境检测|新建世界|实验室|模组|材质包/,
  )
  for (const name of ['好友列表', '退出游戏']) {
    await button(name).click()
    await expect(page.getByRole('dialog')).toContainText(name === '退出游戏' ? '关闭' : '尚未实现')
    await page.keyboard.press('Escape')
  }
  await expect(button('单人游戏')).toBeDisabled()
  await expect(button('多人游戏')).toBeDisabled()
  await ensureCharacter(page)
  await button('多人游戏').click()
  await expect(page.locator('.current-character')).toContainText('River')
  await expect(page.locator('.last-character')).toContainText('暂无记录')
  await expect(page.getByRole('heading', { name: '多人游戏' })).toBeVisible()
  await expect(page.getByLabel('本机开发服地址')).toBeVisible()
  await expect(page.locator('.entries')).toContainText('进程关闭')
  await button('好友房间').click()
  await expect(page.getByLabel('邀请码')).toBeEnabled()
  await expect(page.locator('.entries')).toContainText('房主')
  await expect(page.getByLabel('本机开发服地址')).toHaveCount(0)
  await button('独立服务器').click()
  await expect(page.getByLabel('本机开发服地址')).toBeVisible()
  await button('返回').click()
  await button('选项…').click()
  const mods = button('模组')
  const textures = button('材质包')
  await expect(textures).toBeVisible()
  expect((await mods.boundingBox()).y).toBe((await textures.boundingBox()).y)
  for (const entry of [mods, textures]) {
    await entry.click()
    await expect(page.locator('.pack-manager')).toBeVisible()
    await expect(page.getByRole('combobox')).toHaveCount(0)
    await expect(page.getByRole('searchbox')).toBeVisible()
    await expect(page.getByRole('checkbox')).toHaveCount(0)
    await button('完成').click()
  }
  await button('完成').click()
  await button('辅助功能').click()
  await expect(page.getByLabel('减少动态效果')).toBeVisible()
  await button('完成').click()
  await button('选项…').click()
  await button('界面与声音').click()
  await page.getByLabel('音量').fill('40')
  await button('完成').click()
  await button('环境检测').click()
  const dialog = page.getByRole('dialog')
  await expect(dialog).toContainText('WebGPU')
  await expect(dialog).not.toContainText(/实验室|山谷基准/)
  await expect(dialog.getByRole('link')).toHaveCount(0)
  await page.keyboard.press('Escape')
  await button('界面与声音').click()
  await expect(page.getByLabel('音量')).toHaveValue('40')
  await button('完成').click()
  await button('完成').click()
  await button('语言').click()
  await button('English').click()
  await button('Done').click()
  await page.reload()
  await button('Options…').click()
  await expect(button('Mods')).toBeVisible()
  await button('Texture Packs').click()
  await expect(page.locator('.pack-stats')).toContainText('Texture packs: 1')
  await button('Done').click()
  await button('Done').click()
  await button('Language').click()
  await button('Browser default').click()
  await button('完成').click()
  await expect(button('单人游戏')).toBeVisible()
})

test('a stale world selection cannot start a guest session after the character disappears', async ({
  page,
}) => {
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  let pending
  await page.route(
    '**/gpu_bg*.wasm',
    (route) => {
      pending = route
    },
    { times: 1 },
  )
  await page.getByText('创建', { exact: true }).click()
  await expect.poll(() => !!pending).toBe(true)
  // Simulate removal by another tab while resources are still loading.
  await page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const request = globalThis.indexedDB.deleteDatabase('craftverse-identities')
        request.onsuccess = () => resolve()
        request.onerror = () => reject(request.error)
      }),
  )
  await pending.continue()
  await expect(page.getByRole('alert')).toContainText('当前角色已变更或不可用', { timeout: 15000 })
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(page.getByRole('button', { name: '登录' })).toBeEnabled()
  await expect(page.getByRole('button', { name: '单人游戏' })).toBeDisabled()
  await expect(page.getByRole('button', { name: '多人游戏' })).toBeDisabled()
  await openWorldList(page)
  await expect(page.locator('.last-character')).toContainText('暂无记录')
})

test('the controls guide defaults on, persists its switch and follows remapped keys', async ({
  page,
}) => {
  await page.goto('./')
  const guide = page.locator('.key-guide')
  await expect(guide).toContainText('Enter')
  await page.getByText('选项…').click()
  await page.getByText('界面与声音').click()
  const toggle = page.getByLabel('始终展示键位指南')
  await expect(toggle).toBeChecked()
  await toggle.uncheck()
  await page.reload()
  await expect(page.locator('.home')).toBeVisible()
  await expect(guide).toHaveCount(0)
  await page.getByText('选项…').click()
  await page.getByText('界面与声音').click()
  await toggle.check()
  await page.getByText('完成', { exact: true }).click()
  await page.getByText('键鼠与手柄').click()
  await expect(page.getByLabel('奔跑')).toHaveValue('Shift')
  await expect(page.getByLabel('下蹲 / 下降').first()).toHaveValue('Control')
  await page.getByLabel('趴下', { exact: false }).first().selectOption('KeyC')
  await page.getByLabel('奔跑').selectOption('KeyZ')
  await page.getByLabel('交换破坏和放置键').check()
  await page.reload()
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByText('创建', { exact: true }).click()
  await expect(guide).toContainText('奔跑', { timeout: 15000 })
  await expect(guide.locator('kbd[data-key="Z"]')).toBeVisible()
  await expect(
    guide.locator('.hint-row').filter({ hasText: '破坏' }).getByRole('img'),
  ).toHaveAccessibleName('鼠标右键')
  await page.keyboard.press('F1')
  await expect(guide).toBeHidden()
  await page.keyboard.press('F1')
  await expect(guide).toBeVisible()
})
