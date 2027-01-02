// Only CV_TEST_LOCAL_PACK=1 runs these checks. No screenshots, traces or image fixtures.
import { expect, test } from '@playwright/test'
import { checkBlockPanels, checkPairedStorage } from './block-panels.js'
import { start, simulateLock, openWorldList, selectWorld } from './play-helpers.js'
test.use({
  launchOptions: process.env.CV_EDGE
    ? { channel: 'msedge' }
    : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] },
})

test('local sky supplies the sun and eight distinct moon phases', async ({ request }) => {
  const response = await request.get('./__cv_local_pack.json')
  expect(response.ok()).toBe(true)
  const { celestial, clouds } = await response.json()
  const layer = Buffer.from(clouds, 'base64')
  expect([layer.readUInt32BE(16), layer.readUInt32BE(20)]).toEqual([256, 256])
  expect(celestial).toHaveLength(9)
  expect(new Set(celestial).size).toBe(9)
  for (const encoded of celestial) {
    const bytes = Buffer.from(encoded, 'base64')
    expect([bytes.readUInt32BE(16), bytes.readUInt32BE(20)]).toEqual([32, 32])
  }
})

test('local furnace selects a distinct front in each horizontal orientation', async ({
  request,
}) => {
  const response = await request.get('./__cv_local_pack.json')
  const { blocks, oriented } = await response.json()
  const id = 'craftverse:block:furnace'
  const [side, top, bottom] = blocks[id]
  const variants = oriented.filter(({ state }) => state.id === id)
  expect(variants).toHaveLength(8)
  expect(top.png === bottom.png).toBe(true)
  const fronts = new Set()
  for (const lit of ['false', 'true']) {
    const rows = variants.filter(({ state }) => state.properties.lit === lit)
    expect(new Set(rows.map(({ front }) => front.png)).size).toBe(1)
    fronts.add(rows[0].front.png)
    expect(
      Object.fromEntries(rows.map(({ state, rotation }) => [state.properties.facing, rotation])),
    ).toEqual({ north: 0, east: 90, south: 180, west: 270 })
  }
  expect(new Set([side.png, top.png, ...fronts]).size).toBe(4)
})

async function textured(element, property = 'backgroundImage') {
  await expect
    .poll(() =>
      element.evaluate(
        (el, key) => globalThis.getComputedStyle(el)[key].includes('data:image/png'),
        property,
      ),
    )
    .toBe(true)
}

test('local menu and inventory use the pack including non-placeable items', async ({ page }) => {
  await page.goto('./')
  await textured(page.getByText('单人游戏'), 'borderImageSource')
  for (const icon of ['friends', 'language', 'access'])
    await textured(page.locator('.shortcuts i.' + icon))
  await openWorldList(page)
  await textured(page.getByRole('searchbox'), 'borderImageSource')
  await textured(page.locator('.entries'))
  await page.getByText('新建世界').click()
  await textured(page.locator('.entries'))
  await textured(page.getByLabel('种子'), 'borderImageSource')
  await textured(page.getByLabel('从夜晚开始'))
  await textured(page.getByText('创建', { exact: true }), 'borderImageSource')
  await page.getByText('取消').click()
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: '选项…', exact: true }).click()
  await textured(page.getByRole('button', { name: '完成', exact: true }), 'borderImageSource')
  await page.getByText('辅助功能', { exact: true }).click()
  const reduce = page.getByLabel('减少动态效果')
  await textured(reduce)
  await reduce.check()
  await textured(reduce)
  await textured(page.getByLabel('界面缩放'), 'borderImageSource')
  await simulateLock(page)
  const canvas = await start(page)
  await expect(canvas).toHaveAttribute('data-tiles', '1308')
  await textured(page.locator('.hotbar'))
  await textured(page.locator('.hotbar .cube').first())
  await textured(page.locator('.reticle'))
  await page.keyboard.press('e')
  await textured(page.locator('.sheet'))
  await textured(page.locator('.tab').first())
  await textured(page.locator('.thumb'))
  await textured(page.locator('.choices i').first())
  await expect(page.locator('.choices button')).toHaveCount(45)
  await expect(page.locator('.choices button').first()).toHaveAccessibleName('橡木原木')
  // Four shapes use the very same planks texture. Compare in the page without recording images.
  const distinct = await page.locator('.choices i').evaluateAll((icons) => {
    const previews = icons
      .slice(4, 8)
      .map((icon) => globalThis.getComputedStyle(icon).backgroundImage)
    return new Set(previews.filter((image) => image.includes('data:image/png'))).size
  })
  expect(distinct).toBe(4)
  await page.locator('.choices button').first().click()
  await page.locator('.quickbar button').nth(4).click()
  await expect(page.locator('.quickbar button').nth(4)).toHaveAccessibleName('橡木原木')
  await page.keyboard.press('q')
  await page.locator('.search-tab').click()
  await textured(page.locator('.finder'))
  await page.getByRole('textbox').fill('craftverse:item:yellow_wool')
  const wool = page.locator('.choices').getByRole('button', { name: '黄色羊毛', exact: true })
  await expect(wool).toHaveAccessibleName('黄色羊毛')
  await textured(wool.locator('i'))
  await wool.press('2')
  await page.keyboard.press('Escape')
  await expect(page.locator('.hotbar strong')).toHaveText('黄色羊毛')
  await canvas.click()
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.keyboard.press('e')
  await page.locator('.personal-tab').click()
  const pick = page.locator('.backpack .cell').nth(4)
  await textured(pick)
  await textured(pick.locator('i'))
  await expect(pick.locator('i')).toHaveCSS('clip-path', 'none')
  await pick.click()
  await textured(page.locator('.carried i'))
  await expect(page.locator('.carried i')).toHaveCSS('clip-path', 'none')
})

test('survival uses the pack for slots, skin and interactive recipes', async ({ page }) => {
  test.setTimeout(120000)
  await simulateLock(page)
  await page.goto('./')
  await openWorldList(page)
  await page.getByText('新建世界').click()
  // Seed 8 has moss in reach, supplying both ingredients for the recipe preview.
  await page.getByLabel('种子').fill('8')
  await page.getByLabel('模式').selectOption('survival')
  await page.getByText('创建', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  for (const meter of ['health', 'hunger']) {
    const icon = page.locator('.vitals .' + meter + ' i').first()
    await expect(icon).toBeVisible()
    await textured(icon)
  }
  const canvas = page.locator('canvas')
  await canvas.click()
  await page.mouse.down()
  await expect(canvas).toHaveAttribute('data-edits', '1', { timeout: 20000 })
  await page.mouse.up()
  await page.keyboard.press('e')
  const panel = page.locator('.survival-sheet')
  await textured(panel)
  await expect(panel.locator('.guide,.avatar,.recipes')).toHaveCount(0)
  const bag = panel.locator('.backpack .cell')
  const grid = panel.locator('.grid .cell')
  await expect(bag).toHaveCount(36)
  await expect(panel.locator('.hand')).toHaveCount(9)
  await expect(grid).toHaveCount(4)
  await expect(panel.locator('.armor .cell')).toHaveCount(4)
  const offhand = panel.locator('.offhand .cell')
  for (const icon of await panel.locator('.armor i,.offhand i').all()) await textured(icon)
  await textured(panel.locator('.skin-face').first())
  const toggle = panel.locator('.recipe-toggle')
  await textured(toggle)
  await toggle.click()
  const book = panel.locator('.recipe-book')
  await textured(book)
  expect((await book.boundingBox()).x + (await book.boundingBox()).width).toBeLessThanOrEqual(
    (await panel.boundingBox()).x,
  )
  const search = book.locator('input')
  const results = book.locator('.results button')
  // Only waxing an existing copper chest fits the personal grid.
  await search.fill('箱子')
  await expect(results).toHaveCount(4)
  await expect(
    book.locator('.results').getByRole('button', { name: /^涂蜡的.*铜箱子/ }),
  ).toHaveCount(4)
  await search.fill('熔炉')
  await expect(results).toHaveCount(0)
  await search.fill('木棍')
  await expect(results).toHaveCount(1)
  await textured(results.locator('span'))
  await results.click()
  await expect(panel.locator('.ghost')).toHaveCount(3)
  await expect(panel.locator('.ghost').last()).toHaveAccessibleName('木棍 × 4')
  await search.fill('工作台')
  await expect(results).toHaveCount(1)
  await results.click()
  await expect(panel.locator('.ghost')).toHaveCount(5)
  await expect(panel.locator('.craft')).toBeDisabled()
  await expect(grid.locator('i')).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/苔藓块/)
  await book.locator('.filter').click()
  await expect(results).toHaveCount(0)
  await search.fill('craftverse:item:spade')
  await results.click()
  await expect(panel.locator('.ghost')).toHaveCount(0)
  await expect(grid.locator('i')).toHaveCount(2)
  await textured(panel.locator('.craft i'))
  await page.keyboard.press('Escape')
  await page.keyboard.press('e')
  await expect(grid.locator('i')).toHaveCount(0)
  await expect(bag.first()).toHaveAccessibleName(/苔藓块/)
  await toggle.click()
  await book.locator('.results .available').first().click()
  await panel.locator('.craft').click()
  await expect(bag.first()).toHaveAccessibleName(/云根铲/)
  await toggle.click()
  await expect(book).toHaveCount(0)
  await bag.first().hover()
  await page.keyboard.press('f')
  await expect(offhand).toHaveAccessibleName(/云根铲/)
  await page.keyboard.press('Escape')
  await textured(page.locator('.offhand-hud'))
  await page.keyboard.press('f')
  await expect(page.locator('.hands strong')).toHaveText('云根铲')
  await page.keyboard.press('f')
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.getByText('单人游戏')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.offhand-hud')).toBeVisible({ timeout: 15000 })
  await page.keyboard.press('e')
  await expect(offhand).toHaveAccessibleName(/云根铲/)
  await toggle.click()
  await page.setViewportSize({ width: 560, height: 480 })
  await expect(book.locator('.book-tabs')).toBeInViewport({ ratio: 1 })
  await expect(panel.locator('.craft')).toBeInViewport({ ratio: 1 })
  const locale = (language) =>
    page.evaluate((language) => {
      Object.defineProperty(globalThis.navigator, 'languages', {
        value: [language],
        configurable: true,
      })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, language)
  await locale('en-US')
  await expect(toggle).toHaveAccessibleName('Recipe Book')
  await expect(search).toHaveAttribute('placeholder', 'Search…')
  await locale('fr-FR')
  await expect(toggle).toHaveAccessibleName('配方书')
})

test('only the active creative tab covers the panel edge, even while hovering another tab', async ({
  page,
}) => {
  await start(page)
  await page.keyboard.press('e')
  const tabs = page.locator('.creative-browser .tab')
  await expect(tabs).toHaveCount(13)
  // Include both end caps, a middle tab, and both rows. Check the rendered
  // stacking order without retaining screenshots or any pack image bytes.
  for (const i of [0, 2, 6, 7, 11]) {
    await tabs.nth(i).click()
    await tabs.nth(i === 0 ? 1 : 0).hover()
    await expect(tabs.nth(i)).toHaveAttribute('aria-pressed', 'true')
    const joined = await tabs.evaluateAll((buttons) => {
      const sheet = globalThis.document
        .querySelector('.creative-browser .sheet')
        .getBoundingClientRect()
      const unit = sheet.width / 195
      return buttons.flatMap((button, index) => {
        const box = button.getBoundingClientRect()
        const x = box.left + box.width / 2
        const y = box.top < sheet.top ? sheet.top + unit : sheet.bottom - unit
        return globalThis.document.elementFromPoint(x, y)?.closest('.tab') === button ? [index] : []
      })
    })
    expect(joined).toEqual([i])
    await expect(tabs.nth(i)).toHaveCSS('box-shadow', 'none')
  }
})

test('character screens use the same menu, button and input textures as world selection', async ({
  page,
}) => {
  await page.goto('./')
  const button = (name) => page.getByRole('button', { name, exact: true })
  await button('登录').click()
  await textured(page.locator('.characters .entries'))
  await button('创建角色').click()
  await textured(page.getByLabel('昵称'), 'borderImageSource')
  await textured(button('保存'), 'borderImageSource')
  await textured(page.locator('.skin-face').first())
  await page.getByLabel('昵称').fill('Cedar')
  await page.getByLabel('本地口令').fill('local pack test')
  await page.getByLabel('确认口令').fill('local pack test')
  await button('保存').click()
  await textured(button('删除'), 'borderImageSource')
  await button('导出').click()
  await textured(button('确认并下载角色包'), 'borderImageSource')
})

test('paired storage uses all six rows of the local sheet', async ({ page }) => {
  test.setTimeout(60000)
  await checkPairedStorage(page, true)
})

test('block panels open with a held block without placing or rotating', async ({ page }) => {
  test.setTimeout(160000)
  await checkBlockPanels(page, true)
})

test('local timber has end grain, bark and a separate wooden axe sprite', async ({ request }) => {
  const response = await request.get('./__cv_local_pack.json')
  const { blocks, items } = await response.json()
  const stripped = Object.keys(blocks).filter((id) => id.startsWith('craftverse:block:stripped_'))
  expect(stripped).toHaveLength(25)
  for (const id of stripped) {
    const original = id.replace(':stripped_', ':')
    expect(blocks[id][0].png === blocks[original][0].png, id).toBe(false)
    for (const variant of [id, original]) {
      const [side, top, bottom] = blocks[variant]
      expect(top.png === bottom.png, variant).toBe(true)
      expect(side.png === top.png, variant).toBe(/_(wood|hyphae)$/.test(variant))
    }
  }
  const axe = items['craftverse:item:wooden_axe']
  expect(axe?.startsWith('iVBOR')).toBe(true)
  expect(axe === items['craftverse:item:wooden_pickaxe']).toBe(false)
})

test('local fences keep a distinct bamboo texture and nether brick item', async ({ request }) => {
  const response = await request.get('./__cv_local_pack.json')
  const { blocks, items } = await response.json()
  const fences = Object.keys(blocks).filter((id) => id.endsWith('_fence'))
  expect(fences).toHaveLength(14)
  for (const id of fences) {
    const source = id.endsWith(':nether_brick_fence')
      ? 'craftverse:block:nether_bricks'
      : id.replace(/_fence$/, '_planks')
    const face = blocks[id][0].png
    expect(face?.startsWith('iVBOR'), id).toBe(true)
    expect(face === blocks[source][0].png, id).toBe(id !== 'craftverse:block:bamboo_fence')
  }
  const brick = items['craftverse:item:nether_brick']
  expect(brick?.startsWith('iVBOR')).toBe(true)
  expect(brick === blocks['craftverse:block:nether_bricks'][0].png).toBe(false)
})
