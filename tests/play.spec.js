import { resumeAtSummit } from './world-fixtures.js'
import {
  dualSense,
  openPause,
  start,
  simulateLock,
  openWorldList,
  selectWorld,
} from './play-helpers.js'
import { test, expect } from '@playwright/test'
test.use({
  launchOptions: {
    channel: process.env.CV_EDGE ? 'msedge' : 'chromium',
    args: process.env.CV_EDGE ? [] : ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
  },
})
test('first click captures, Escape releases, recapture keeps orientation', async ({ page }) => {
  if (!process.env.CV_NATIVE_LOCK) await simulateLock(page)
  const canvas = await start(page)
  const view = () => canvas.getAttribute('data-view')
  const locked = () => page.evaluate(() => !!globalThis.document.pointerLockElement)
  const before = await view()
  await canvas.click()
  await expect.poll(locked).toBe(true)
  expect(await view()).toBe(before)
  await page.mouse.move(700, 460)
  await expect.poll(view).not.toBe(before)
  await page.keyboard.press('Escape')
  await expect.poll(locked).toBe(false)
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'true')
  const stopped = await view()
  await page.mouse.move(100, 80)
  await page.getByRole('button', { name: '继续', exact: true }).click()
  await canvas.click()
  await expect.poll(locked).toBe(true)
  expect(await view()).toBe(stopped)
})

test('lock denial remains recoverable', async ({ page }) => {
  await page.addInitScript(() => {
    globalThis.Element.prototype.requestPointerLock = () => Promise.reject(new Error())
  })
  const canvas = await start(page)
  await canvas.click()
  await expect(page.getByRole('alert')).toContainText('再次点击')
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(page.locator('.shelf')).toBeVisible()
})
test('flight and movement stop on pause', async ({ page }) => {
  const canvas = await start(page)
  const eye = () => canvas.getAttribute('data-eye')
  const startAt = await eye()
  await page.keyboard.press('f')
  await page.keyboard.press('Home')
  await expect(canvas).toHaveAttribute('data-flying', 'false')
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await expect(canvas).toHaveAttribute('data-flying', 'true')
  await page.keyboard.down('Space')
  await page.keyboard.down('w')
  await expect.poll(eye).not.toBe(startAt)
  await page.keyboard.press('Escape')
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'true')
  const last = await eye()
  await page.keyboard.up('Space')
  await page.keyboard.up('w')
  await page.keyboard.press('Escape')
  await page.evaluate(
    () =>
      new Promise((r) =>
        globalThis.requestAnimationFrame(() => globalThis.requestAnimationFrame(r)),
      ),
  )
  expect(await eye()).toBe(last)
})
test('capture consumes the first click, one short press produces one edit', async ({ page }) => {
  await simulateLock(page)
  const canvas = await start(page)
  await canvas.click()
  const original = await canvas.getAttribute('data-target')
  expect(original).toBeTruthy()
  await expect(canvas).toHaveAttribute('data-edits', '0')
  await page.mouse.down({ button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.mouse.up({ button: 'right' })
  const hit = (await canvas.getAttribute('data-target')).split(',').map(Number)
  const face = original.split(',').map(Number)
  expect(hit.slice(0, 3)).toEqual(face.slice(0, 3).map((v, i) => v + face[i + 3]))
  await page.mouse.click(640, 360)
  await expect(canvas).toHaveAttribute('data-edits', '2')
  await expect(canvas).toHaveAttribute('data-target', original)
})
test('creative search replaces a slot, hidden HUD preserves wheel and number controls', async ({
  page,
}) => {
  await start(page)
  const selected = page.locator('.hotbar [aria-current=true]')
  await page.keyboard.press('8')
  await expect(selected).toHaveText('8')
  await page.keyboard.press('e')
  await page.locator('.search-tab').click()
  await page.getByRole('textbox').fill('深板岩')
  await page.locator('.choices').getByRole('button', { name: '深板岩', exact: true }).press('8')
  await page.keyboard.press('Escape')
  await expect(selected).toHaveAttribute('title', '深板岩')
  await page.keyboard.press('F1')
  await expect(selected).toHaveCount(0)
  await page.keyboard.press('9')
  await page.mouse.wheel(0, 100)
  await page.keyboard.press('F1')
  await expect(selected).toHaveText('1')
})
test('stream settles, releases on exit and cancels a second world during admission', async ({
  page,
}) => {
  test.setTimeout(60000)
  const canvas = await start(page)
  await page.evaluate(() =>
    globalThis.addEventListener('cv-release', (e) => {
      ;(globalThis.released ??= []).push(e.detail)
    }),
  )
  const settled = () =>
    expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 25000 })
  await settled()
  const x = async () => Number((await canvas.getAttribute('data-eye')).split(',')[0])
  const origin = await x()
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await page.keyboard.down('Space')
  await page.keyboard.down('w')
  await expect.poll(x, { timeout: 12000 }).toBeGreaterThan(origin + 10)
  await page.keyboard.up('w')
  await page.keyboard.up('Space')
  await page.keyboard.down('s')
  await expect.poll(x, { timeout: 12000 }).toBeLessThan(origin + 4)
  await page.keyboard.up('s')
  await settled()
  await openPause(page)
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill('Second')
  await page.getByText('创建', { exact: true }).click()
  await openPause(page)
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect
    .poll(() => page.evaluate(() => globalThis.released))
    .toEqual([Array(5).fill(0), Array(5).fill(0)])
})
test('snow summit round trip converges after negative chunk seams and turns', async ({ page }) => {
  test.setTimeout(90000)
  await simulateLock(page)
  await page.addInitScript(() =>
    globalThis.localStorage.setItem('craftverse.settings.1', JSON.stringify({ distance: 4096 })),
  )
  const canvas = await resumeAtSummit(page)
  await canvas.click()
  const coords = async () => (await canvas.getAttribute('data-eye')).split(',').map(Number)
  const [x, y, z] = await coords()
  expect(x).toBeCloseTo(5487.5, 0)
  expect(z).toBeLessThan(0)
  expect(y).toBeGreaterThan(1200)
  const settle = async () => {
    await expect(canvas).toHaveAttribute('data-horizon', /^4096,4096,\d+,\d+,0,\d,100,/, {
      timeout: 25000,
    })
    await expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 25000 })
    await expect
      .poll(async () => (await canvas.getAttribute('data-render')).split(',').slice(1, 3), {
        timeout: 25000,
      })
      .toEqual(['0', '0'])
    const levels = (await canvas.getAttribute('data-render')).split(',').slice(4).map(Number)
    expect(levels.reduce((a, b) => a + b, 0)).toBe(416)
  }
  // The current summit has negative Z. Fly south across those seams.
  await page.evaluate(() =>
    globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementX: 628 })),
  )
  await expect(canvas).toHaveAttribute('data-view', /^1\.57/)
  await settle()
  await page.screenshot({ path: 'dist/play/summit.png' })
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await page.keyboard.down('w')
  await expect.poll(async () => (await coords())[2], { timeout: 25000 }).toBeGreaterThan(z + 36)
  await page.keyboard.up('w')
  await settle()
  await page.screenshot({ path: 'dist/play/span.png' })
  await page.evaluate(() =>
    globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementX: 1257 })),
  )
  await expect
    .poll(async () => Number((await canvas.getAttribute('data-view')).split(',')[0]))
    .toBeGreaterThan(3)
  await page.keyboard.down('w')
  await expect.poll(async () => (await coords())[2], { timeout: 25000 }).toBeLessThan(z + 3)
  await page.keyboard.up('w')
  await settle()
  await page.screenshot({ path: 'dist/play/return.png' })
})
test('resolve elevated silhouettes from the foothills', async ({ page }) => {
  test.setTimeout(120000)
  await simulateLock(page)
  const canvas = await start(page)
  await canvas.click()
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await expect(canvas).toHaveAttribute('data-flying', 'true')
  const y = async () => Number((await canvas.getAttribute('data-eye')).split(',')[1])
  const initial = await y()
  await page.keyboard.down('Space')
  await expect.poll(y, { timeout: 45000 }).toBeGreaterThan(initial + 9)
  await page.keyboard.up('Space')
  await page.evaluate(() =>
    globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementY: -135 })),
  )
  await expect
    .poll(async () => (await canvas.getAttribute('data-render')).split(',').slice(1, 3), {
      timeout: 45000,
    })
    .toEqual(['0', '0'])
  await page.screenshot({ path: 'dist/play/foothills.png' })
})
test('a lamp tower crosses sections with live GPU uploads and returns to the original ground', async ({
  page,
}) => {
  test.setTimeout(90000)
  await simulateLock(page)
  const canvas = await start(page)
  await canvas.click()
  await page.keyboard.press('9')
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await expect(canvas).toHaveAttribute('data-flying', 'true')
  await expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 30000 })
  const result = await canvas.evaluate(async (el) => {
    const frame = () => new Promise((r) => globalThis.requestAnimationFrame(r))
    const key = (code, down) =>
      globalThis.dispatchEvent(new globalThis.KeyboardEvent(down ? 'keydown' : 'keyup', { code }))
    const y = () => Number(el.dataset.eye.split(',')[1])
    const surface = () => Number(el.dataset.target.split(',')[1])
    globalThis.dispatchEvent(new globalThis.MouseEvent('mousemove', { movementY: 600 }))
    await frame()
    await frame()
    const base = y(),
      ground = surface()
    const uploads = []
    async function edit(button) {
      for (const type of ['mousedown', 'mouseup'])
        el.dispatchEvent(new globalThis.MouseEvent(type, { button, bubbles: true }))
      await frame()
      uploads.push(Number(el.dataset.render.split(',')[1]))
    }
    // Hold jump throughout the ascent. Repeated presses can toggle flight
    // off. Counter with descend while placing so the eye stays in reach.
    key('Space', true)
    for (let i = 0; i < 18; i++) {
      key('ControlLeft', false)
      for (let n = 0; n < 40 && y() - base <= i + 1.15; n++) await frame()
      key('ControlLeft', true)
      await edit(2)
    }
    key('Space', false)
    key('ControlLeft', false)
    const top = surface()
    for (let i = 18; i > 0; i--) {
      key('ControlLeft', true)
      for (let n = 0; n < 40 && y() - base >= i + 1.65; n++) await frame()
      key('ControlLeft', false)
      await edit(0)
    }
    return {
      height: top - ground,
      delta: surface() - ground,
      count: Number(el.dataset.edits),
      uploads,
    }
  })
  expect(result.height).toBe(18)
  expect(result.delta).toBe(0)
  expect(result.count).toBe(36)
  expect(result.uploads.filter((n) => n > 0).length).toBeGreaterThan(30)
})

test('inventory and hotbar follow English and unsupported language changes', async ({ page }) => {
  await start(page)
  const language = (tag) =>
    page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
  await language('en-GB')
  await expect(page.locator('.hotbar strong')).toHaveText('Grass Block')
  await expect(page.locator('.session')).toContainText(/Autosave pending|Saving|Saved/)
  await page.keyboard.press('e')
  await page.locator('.search-tab').click()
  await expect(page.getByRole('textbox')).toHaveAccessibleName('Search blocks')
  await language('fr-FR')
  await expect(page.getByRole('textbox')).toHaveAccessibleName('搜索方块')
  await page.keyboard.press('Escape')
  await expect(page.locator('.hotbar strong')).toHaveText('草方块')
})

test('paused character policies block edits and survive OPFS reopen', async ({ page }) => {
  test.setTimeout(60000)
  await simulateLock(page)
  const canvas = await start(page)
  const policy = page.getByRole('combobox', { name: '角色模式' })
  for (const name of ['adventure', 'spectator']) {
    await page.keyboard.press('Escape')
    await page.locator('.world-settings').click()
    await policy.selectOption(name)
    await expect(policy).toHaveValue(name)
    await page.keyboard.press('Escape')
    await page.locator('.resume').click()
    await canvas.click()
    await page.mouse.click(500, 380, { button: 'right' })
    await page.mouse.click(500, 380)
    await page.keyboard.press('Escape')
    await expect(canvas).toHaveAttribute('data-edits', '0')
    await page.locator('.world-settings').click()
    await expect(policy).toHaveValue(name)
    await page.keyboard.press('Escape')
    await page.locator('.resume').click()
  }
  await page.keyboard.press('Escape')
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.shelf')).toBeVisible()
  await page.reload()
  await selectWorld(page)
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  await page.keyboard.press('Escape')
  await page.locator('.world-settings').click()
  await expect(policy).toHaveValue('spectator')
  await policy.selectOption('base')
  await page.keyboard.press('Escape')
  await page.locator('.resume').click()
  await canvas.click()
  await page.mouse.click(500, 380, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
})

test('stone button opens a two-cell door through two wire segments', async ({ page }) => {
  test.setTimeout(100000)
  await simulateLock(page)
  await page.setViewportSize({ width: 1280, height: 800 })
  const canvas = await start(page, '7')
  // A level ledge three blocks ahead on seed 7.
  const ground = 99
  const eye = Number((await canvas.getAttribute('data-eye')).split(',')[1])
  const look = async (z) => {
    const yaw = Math.atan2(z, 3)
    const pitch = -Math.atan2(eye - ground - 1, Math.hypot(z, 3))
    await canvas.evaluate(
      (el, [yaw, pitch]) => {
        const [x, y] = el.dataset.view.split(',').map(Number)
        globalThis.dispatchEvent(
          new globalThis.MouseEvent('mousemove', {
            movementX: Math.round((yaw - x) / 0.0025),
            movementY: Math.round((y - pitch) / 0.0025),
          }),
        )
      },
      [yaw, pitch],
    )
  }
  const target = (z, y) => new RegExp('^-2037,' + y + ',' + (-1016 + z) + ',')
  let edits = 0
  for (const [id, z] of [
    ['oak_door', 1],
    ['redstone_wire', 0],
    ['redstone_wire', -1],
    ['stone_button', -2],
  ]) {
    await page.keyboard.press('e')
    await page.locator('.search-tab').click()
    await page.getByRole('textbox').fill('craftverse:item:' + id)
    await page.locator('.choices button').press('1')
    await page.keyboard.press('Escape')
    await canvas.click()
    await look(z)
    await expect(canvas).toHaveAttribute('data-target', target(z, ground))
    await page.mouse.click(640, 400, { button: 'right' })
    await expect(canvas).toHaveAttribute('data-edits', String(++edits))
  }
  await expect(canvas).toHaveAttribute('data-target', target(-2, ground + 1))
  await page.keyboard.press('r')
  await look(1)
  await expect(canvas).toHaveAttribute('data-target', target(1, ground))
  await expect(canvas).toHaveAttribute('data-target', target(1, ground + 1), { timeout: 45000 })
  await expect(canvas).toHaveAttribute('data-edits', '4')
})

test('blur releases controls and opens the same menu as Escape until explicitly resumed', async ({
  page,
}) => {
  await simulateLock(page)
  const canvas = await start(page)
  const session = page.locator('.session')
  await expect(session).toBeHidden()
  await expect(page.locator('.key-guide')).toBeVisible()
  await canvas.click()
  await page.keyboard.down('w')
  await page.evaluate(() => globalThis.dispatchEvent(new Event('blur')))
  await expect(session).toBeVisible()
  await expect(session.getByRole('button')).toHaveText([
    '继续',
    '多人游戏设置',
    '手动保存',
    '世界设置',
    '设置',
    '保存并返回主菜单',
  ])
  await expect(page.locator('.key-guide')).toBeHidden()
  const eye = await canvas.getAttribute('data-eye')
  await page.evaluate(() => globalThis.dispatchEvent(new Event('focus')))
  await expect(session).toHaveAttribute('data-paused', 'true')
  await page.getByRole('button', { name: '多人游戏设置' }).click()
  await expect(page.getByRole('dialog')).toContainText('保存并开放好友房间')
  await page.keyboard.press('Escape')
  await expect(page.getByRole('dialog')).toHaveCount(0)
  await expect(session).toBeVisible()
  await expect(canvas).toHaveAttribute('data-eye', eye)
  await page.keyboard.up('w')
  await page.keyboard.press('Escape')
  await expect(session).toBeHidden()
  await page.keyboard.press('e')
  await expect(page.locator('.inventory')).toBeVisible()
  await page.evaluate(() => globalThis.dispatchEvent(new Event('blur')))
  await expect(page.locator('.resume')).toBeVisible()
})

test('only the multiplayer switch keeps the world ticking behind the game menu', async ({
  page,
}) => {
  test.setTimeout(60000)
  await page.route('**/__cv_room', (route) =>
    route.fulfill({ json: { code: '123456', owner: 'owner', offers: [] } }),
  )
  await start(page)
  await page.keyboard.press('Escape')
  const save = page.getByRole('button', { name: '手动保存' })
  const clock = async () => {
    await save.click()
    await expect(save).toBeEnabled()
    return page.evaluate(async () => {
      const dir = await navigator.storage.getDirectory()
      const file = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
      const read = async (name) =>
        JSON.parse(await (await (await dir.getFileHandle(name)).getFile()).text())
      const { id, save } = await read(file)
      const sim = await read('craftverse-' + id + '-' + save.records.simulation + '.dat')
      return Object.values(sim.cycles)[0].tick
    })
  }
  const solo = await clock()
  const options = page.locator('.multiplayer-settings')
  await options.click()
  const room = page.getByRole('dialog')
  await room.locator('[data-back]').click()
  expect(await clock()).toBe(solo)
  await options.click()
  await room.locator('.share').click()
  await expect(room.locator('.room-code')).toBeVisible()
  await room.locator('[data-back]').click()
  await expect.poll(clock).toBeGreaterThan(solo)
  await options.click()
  await room.locator('.share').click()
  await expect(room.locator('.room-code')).toHaveCount(0)
  await room.locator('[data-back]').click()
  const stopped = await clock()
  await page.evaluate(() => new Promise((r) => setTimeout(r, 250)))
  expect(await clock()).toBe(stopped)
})

test('DualSense separates posture, flight and directional shortcuts from menus', async ({
  page,
}) => {
  test.setTimeout(180000)
  const press = await dualSense(page)
  const canvas = await start(page)
  const session = page.locator('.session')
  const y = async () => Number((await canvas.getAttribute('data-eye')).split(',')[1])
  await press(-1)
  const standing = await y()
  await press(1)
  await expect(session).toHaveAttribute('data-paused', 'false')
  await expect.poll(y).toBeLessThan(standing)
  const crouched = await y()
  await press(1)
  await expect.poll(y).toBe(standing)
  await press(11)
  await expect.poll(y).toBeLessThan(crouched)
  await press(11)
  await expect.poll(y).toBe(standing)
  await page.keyboard.press('z')
  await press(-1)
  await expect.poll(y).toBeLessThan(crouched)
  await page.keyboard.press('z')
  await press(-1)
  await expect.poll(y).toBe(standing)
  const selected = page.locator('.hotbar [aria-current=true] .cube')
  await expect(selected).toHaveCount(1)
  await press(13)
  await expect(selected).toHaveCount(0)
  for (const view of [1, 2, 0]) {
    await press(12)
    await expect(canvas).toHaveAttribute('data-perspective', String(view))
    if (view) await page.screenshot({ path: 'dist/ui/controller-view-' + view + '.png' })
  }
  await press(14)
  await expect(page.locator('.emotes button').first()).toBeFocused()
  await press(0)
  await expect(page.locator('.emotes')).toHaveCount(0)
  await press(15)
  const chat = page.locator('dialog .chat')
  await expect(chat.locator('input')).toBeFocused()
  await expect(chat).toContainText('👋')
  await chat.locator('input').fill('hello')
  await page.keyboard.press('Enter')
  await expect(chat).toContainText('hello')
  await press(1)
  await expect(session).toHaveAttribute('data-paused', 'false')
  await press(9)
  await expect(session).toHaveAttribute('data-paused', 'true')
  await press(1)
  await expect(session).toHaveAttribute('data-paused', 'false')
  // Model four 60 Hz samples even on software GPUs with slow wall-clock frames.
  await page.evaluate(async () => {
    const raf = globalThis.requestAnimationFrame
    let time = performance.now()
    globalThis.requestAnimationFrame = (cb) => raf(() => cb(time))
    try {
      for (const key of [-1, 0, -1, 0, -1]) {
        globalThis.padKey = key
        time += 17
        await new Promise((resolve) => raf(resolve))
      }
    } finally {
      globalThis.requestAnimationFrame = raf
    }
  })
  await expect(canvas).toHaveAttribute('data-flying', 'true')
  await press(0)
  const high = await y()
  await press(1)
  await expect.poll(y).toBeLessThan(high)
  await expect(session).toHaveAttribute('data-paused', 'false')
})
