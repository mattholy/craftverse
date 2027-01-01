import { header, localPlayer, playerKey, publishRecords } from './world-fixtures.js'
import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { test, expect, chromium } from '@playwright/test'
import { mkdtempDisposableSync, readFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import {
  openPause,
  simulateLock,
  openWorldList,
  selectWorld,
  ensureCharacter,
} from './play-helpers.js'

const launchOptions = process.env.CV_EDGE
  ? { channel: 'msedge', args: ['--use-angle=metal', '--enable-gpu'] }
  : { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] }
test.use({ launchOptions })
async function session(path, baseURL, run) {
  const context = await chromium.launchPersistentContext(path, {
    baseURL,
    locale: 'zh-CN',
    ...launchOptions,
  })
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
  await page.locator('.home, .browser-menu').waitFor()
  if (await page.locator('.home').isVisible()) await openWorldList(page)
  await page.getByText('新建世界').click()
  await page.getByLabel('世界名称').fill(name)
  await page.getByLabel('种子').fill(seed)
  await page.getByText('创建', { exact: true }).click()
  return waitForWorld(page)
}
async function enter(page, name) {
  await selectWorld(page, name)
  await page.getByText('进入', { exact: true }).click()
  return waitForWorld(page)
}
async function waitForWorld(page) {
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  return page.locator('canvas')
}
async function leave(page) {
  await openPause(page)
  await page.getByRole('button', { name: '返回主菜单' }).click()
  await expect(page.getByText('单人游戏')).toBeVisible()
}
// Keep the two taps inside the 300 ms flight window even when a frame
// stalls between Playwright commands during terrain loading.
async function doubleJump(page) {
  await page.evaluate(() => {
    for (const type of ['keydown', 'keyup', 'keydown', 'keyup'])
      globalThis.dispatchEvent(new globalThis.KeyboardEvent(type, { code: 'Space' }))
  })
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
        const canvas = await create(page, name, seed)
        await canvas.click()
        await doubleJump(page)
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
        await openWorldList(page)
        const row = page.locator('li').filter({ has: page.getByText(name, { exact: true }) })
        await expect(row).toContainText(seed)
        await expect(row.locator('.last-character')).toContainText('上次角色：River')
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
  await leave(page)
  await create(page, 'Other', '2')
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
  await openWorldList(page)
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
  await openWorldList(page)
  await expect(page.locator('li')).toHaveCount(2)
  await enter(page, 'Other')
  await leave(page)
  await enter(page, 'First')
})
test('a blocked worker cannot acknowledge an edit made during publication', async ({ page }) => {
  test.setTimeout(40000)
  await simulateLock(page)
  await page.goto('./')
  const canvas = await create(page, 'Delayed', '42')
  await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const [name] = await Array.fromAsync(dir.keys())
    await new Promise((ready) => {
      navigator.locks.request(
        name,
        () =>
          new Promise((release) => {
            globalThis.finishSave = release
            ready()
          }),
      )
    })
  })
  await canvas.click()
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  const status = page.locator('[data-save]')
  await expect(status).toHaveAttribute('data-save', 'saving', { timeout: 12000 })
  await page.mouse.click(640, 360)
  await expect(canvas).toHaveAttribute('data-edits', '2')
  await page.keyboard.press('Escape')
  await expect(status).toHaveText('正在保存…')
  await page.evaluate(() => globalThis.finishSave())
  await expect(status).toHaveAttribute('data-save', 'dirty')
  await expect(status).toHaveText('已保存', { timeout: 10000 })
  const save = await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const name = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
    const file = await (await dir.getFileHandle(name)).getFile()
    return JSON.parse(await file.text()).save
  })
  expect(save.revision).toBe(2)
  expect(save.records.simulation).toBeTruthy()
  expect(Object.keys(save.records)).toHaveLength(3)
  const result = await state(canvas)
  await page.reload()
  const restored = await enter(page, 'Delayed')
  await expect.poll(() => state(restored)).toEqual(result)
})
test('failed exit stays paused and can retry in the current language', async ({ page }) => {
  await page.goto('./')
  const canvas = await create(page, 'Retry', '42')
  await openPause(page)
  await page.getByRole('button', { name: '手动保存' }).click()
  await expect(page.locator('[data-save]')).toHaveText('已保存')
  await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const name = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
    const file = await dir.getFileHandle(name)
    const original = await (await file.getFile()).text()
    const write = async (value) => {
      const out = await file.createWritable()
      await out.write(value)
      await out.close()
    }
    globalThis.repair = () => write(original)
    await write('{')
  })
  await page.keyboard.press('Escape')
  await page.keyboard.press('9')
  await expect(page.locator('.hotbar strong')).toHaveText('荧石')
  await openPause(page)
  await page.getByRole('button', { name: '保存并返回主菜单' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-paused', 'true')
  await expect(page.getByRole('alert')).toContainText('保存失败')
  await expect(canvas).toHaveAttribute('data-edits', '0')
  for (const [tag, button] of [
    ['en-GB', 'Retry save'],
    ['fr-FR', '重试保存'],
  ]) {
    await page.evaluate((tag) => {
      Object.defineProperty(navigator, 'languages', { value: [tag], configurable: true })
      globalThis.dispatchEvent(new Event('languagechange'))
    }, tag)
    await expect(page.getByRole('button', { name: button })).toBeEnabled()
  }
  await page.evaluate(() => globalThis.repair())
  await page.getByRole('button', { name: '重试保存' }).click()
  await expect(page.locator('[data-save]')).toHaveText('已保存')
  await leave(page)
  await enter(page, 'Retry')
  await expect(page.locator('.hotbar strong')).toHaveText('荧石')
})

test('manual save restores both sides of a chunk seam, camera and custom hotbar', async ({
  page,
}) => {
  test.setTimeout(60000)
  await simulateLock(page)
  await page.goto('./')
  const canvas = await create(page, 'Seam', '42')
  await page.keyboard.press('8')
  await page.keyboard.press('e')
  await page.locator('.search-tab').click()
  await page.getByRole('textbox').fill('深板岩')
  await page.locator('.choices').getByRole('button', { name: '深板岩', exact: true }).press('8')
  await page.keyboard.press('e')
  await canvas.click()
  await page.keyboard.press('Space')
  await page.keyboard.press('Space')
  await expect(canvas).toHaveAttribute('data-flying', 'true')
  await expect(canvas).toHaveAttribute('data-stream', '25,0,0,409600,25', { timeout: 20000 })
  const hits = await canvas.evaluate(async (el) => {
    const frame = () => new Promise((resolve) => globalThis.requestAnimationFrame(resolve))
    const key = (code, pressed) =>
      globalThis.dispatchEvent(
        new globalThis.KeyboardEvent(pressed ? 'keydown' : 'keyup', { code }),
      )
    const x = () => Number(el.dataset.eye.split(',')[0])
    const seam = (Math.floor(x() / 16) + 1) * 16
    // Clear the rising ground between this spawn and the next chunk.
    const y = () => Number(el.dataset.eye.split(',')[1])
    const clearance = y() + 3.5
    key('Space', true)
    for (let i = 0; i < 90 && y() < clearance; i++) await frame()
    key('Space', false)
    globalThis.dispatchEvent(
      new globalThis.MouseEvent('mousemove', { movementY: 600, movementX: 10 }),
    )
    const edits = []
    for (const goal of [seam - 0.75, seam + 0.25]) {
      key('KeyW', true)
      for (let i = 0; i < 180 && x() < goal; i++) await frame()
      key('KeyW', false)
      await frame()
      edits.push(el.dataset.target)
      for (const type of ['mousedown', 'mouseup'])
        el.dispatchEvent(new globalThis.MouseEvent(type, { button: 0, bubbles: true }))
      await frame()
    }
    return edits
  })
  const xs = hits.map((hit) => Number(hit.split(',')[0]))
  expect(xs[1] % 16).toBeCloseTo(0)
  expect(xs[1] - xs[0]).toBe(1)
  await expect(canvas).toHaveAttribute('data-edits', '2')
  await page.keyboard.press('Escape')
  const before = await state(canvas)
  await page.getByRole('button', { name: '手动保存' }).click()
  await expect(page.locator('[data-save]')).toHaveText('已保存')
  await leave(page)
  const loaded = await enter(page, 'Seam')
  await expect.poll(() => state(loaded)).toEqual(before)
  await expect(page.locator('.hotbar [aria-current=true]')).toHaveText('8')
  await expect(page.locator('.hotbar strong')).toHaveText('深板岩')
  const regions = await page.evaluate(async () => {
    const dir = await navigator.storage.getDirectory()
    const name = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
    const file = await (await dir.getFileHandle(name)).getFile()
    const { save, id } = JSON.parse(await file.text())
    const result = []
    for (const [key, hash] of Object.entries(save.records))
      if (key.startsWith('surface/')) {
        const record = await (
          await dir.getFileHandle('craftverse-' + id + '-' + hash + '.dat')
        ).getFile()
        result.push(JSON.parse(await record.text()))
      }
    return result
  })
  expect(regions).toHaveLength(2)
  expect(regions.map(([instance]) => instance)).toEqual([
    'craftverse:world:overworld',
    'craftverse:world:overworld',
  ])
  for (const hit of hits)
    expect(regions.flatMap(([, edits]) => edits)).toContainEqual([
      hit.split(',').slice(0, 3).map(Number),
      null,
    ])
})

// Exercise the exact Worker emitted by Vite with the engine's optional full
// archive, then check the live journal and the decoded Rust session separately.
function probe(mode, id, slot, input) {
  return execFileSync(
    'cargo',
    [
      'run',
      '--quiet',
      '--locked',
      '-p',
      'craftverse-content',
      '--example',
      'opfs_probe',
      '--',
      mode,
      id,
      String(slot),
    ],
    { input },
  )
}
async function publishRealm(page, workerUrl, world, realm, player) {
  await publishRecords(
    page,
    workerUrl,
    world,
    player ? { realm, [playerKey(world)]: JSON.stringify(player) } : { realm },
  )
}
test('same seed, distinct live players and three official dimensions per OPFS world', async ({
  baseURL,
}) => {
  test.setTimeout(120000)
  const profile = mkdtempDisposableSync(join(tmpdir(), 'cv-realms-'))
  const names = ['Ochre', 'Indigo']
  const saved = []
  let workerUrl
  try {
    await session(profile.path, baseURL, async (page) => {
      page.on('worker', (worker) => {
        if (worker.url().includes('save.worker')) workerUrl = worker.url()
      })
      for (const [slot, name] of names.entries()) {
        const canvas = await create(page, name, '42')
        const origin = await state(canvas)
        if (slot) expect(origin).toEqual(saved[0].origin)
        await canvas.click()
        await page.keyboard.press(slot ? '9' : '8')
        await page.mouse.click(640, 360, { button: slot ? 'right' : 'left' })
        await expect(canvas).toHaveAttribute('data-edits', '1')
        await page.keyboard.press('Space')
        await page.keyboard.press('Space')
        await expect(canvas).toHaveAttribute('data-flying', 'true')
        if (slot) {
          await page.keyboard.down('Space')
          await expect.poll(async () => (await state(canvas))[0]).not.toBe(origin[0])
          await page.keyboard.up('Space')
        }
        await page.keyboard.press('Escape')
        const result = await state(canvas)
        await leave(page)
        const world = await header(page, name)
        const realm = probe('write', world.id, slot).toString('base64')
        saved.push({ origin, result, id: world.id, realm })
        await publishRealm(page, workerUrl, world, realm)
      }
    })
    expect(saved[0].id).not.toBe(saved[1].id)
    expect(saved[0].result[0]).not.toBe(saved[1].result[0])
    await session(profile.path, baseURL, async (page) => {
      for (const slot of [1, 0]) {
        const name = names[slot]
        const canvas = await enter(page, name)
        await expect.poll(() => state(canvas)).toEqual(saved[slot].result)
        await expect(page.locator('.hotbar [aria-current=true]')).toHaveText(slot ? '9' : '8')
        await page.keyboard.press('3')
        await leave(page)
        const world = await header(page, name)
        expect(world.id).toBe(saved[slot].id)
        const realm = await page.evaluate(async (world) => {
          const dir = await navigator.storage.getDirectory()
          const file = await dir.getFileHandle(
            'craftverse-' + world.id + '-' + world.save.records.realm + '.dat',
          )
          return (await file.getFile()).text()
        }, world)
        expect(realm).toEqual(saved[slot].realm)
        probe('read', world.id, slot, Buffer.from(realm, 'base64'))
      }
      // Even with a fresh file digest, a different world's embedded ID is invalid.
      await publishRealm(page, workerUrl, await header(page, names[0]), saved[1].realm)
      await selectWorld(page, names[0])
      await page.getByText('进入', { exact: true }).click()
      await expect(page.getByRole('alert')).toContainText('无法打开世界')
      await leave(page)
      await enter(page, names[1])
    })
  } finally {
    profile.remove()
  }
})

test('same-name local identities share edits but keep separate hotbars and positions', async ({
  page,
}) => {
  test.setTimeout(60000)
  await simulateLock(page)
  await page.goto('./')
  const button = (name) => page.getByRole('button', { name, exact: true })
  async function identity() {
    await button('创建角色').click()
    await page.getByLabel('昵称').fill('River')
    await page.getByLabel('本地口令').fill('opfs fixture only')
    await page.getByLabel('确认口令').fill('opfs fixture only')
    await button('保存').click()
    await expect(page.locator('.card[data-current=true]')).toContainText('River')
    const code = await page.locator('.card[data-current=true] .name small').innerText()
    await button('返回').click()
    return code
  }
  await button('登录').click()
  const firstCode = await identity()
  const first = await create(page, 'Shared', '42')
  const start = await state(first)
  await first.click()
  await page.keyboard.press('9')
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(first).toHaveAttribute('data-edits', '1')
  const edited = await state(first)
  expect(edited[1]).not.toBe(start[1])
  await doubleJump(page)
  await page.keyboard.down('Space')
  await expect.poll(async () => (await state(first))[0]).not.toBe(start[0])
  await page.keyboard.up('Space')
  await page.keyboard.press('Escape')
  const saved = await state(first)
  await leave(page)
  const menu = page.getByRole('button', { name: /角色管理/ })
  await menu.click()
  const secondCode = await identity()
  expect(secondCode).not.toEqual(firstCode)
  await openWorldList(page)
  await expect(page.locator('.current-character')).toContainText(secondCode)
  await expect(page.locator('.last-character.different')).toContainText(firstCode)
  const second = await enter(page, 'Shared')
  await expect.poll(() => state(second)).toEqual(edited)
  await expect(page.locator('.hotbar strong')).toHaveText('草方块')
  await page.keyboard.press('2')
  await leave(page)
  await menu.click()
  await page.locator('.card[data-current=false] .summary').click()
  await button('返回').click()
  await openWorldList(page)
  await expect(page.locator('.current-character')).toContainText(firstCode)
  await expect(page.locator('.last-character.different')).toContainText(secondCode)
  const original = await enter(page, 'Shared')
  await expect.poll(() => state(original)).toEqual(saved)
  await expect(page.locator('.hotbar strong')).toHaveText('荧石')
  await leave(page)
  const { save } = await header(page, 'Shared')
  const keys = Object.keys(save.records).filter((k) => k.startsWith('player/'))
  expect(keys).toHaveLength(2)
  for (const k of keys) expect(k).toMatch(/^player\/[A-Za-z0-9_-]{43}$/)
})

test('a second tab cannot write until the first disappears', async ({ page, context }) => {
  await page.goto('./')
  await create(page, 'Lease', '42')
  const other = await context.newPage()
  await other.goto('./')
  await selectWorld(other)
  await other.getByText('进入', { exact: true }).click()
  await expect(other.getByRole('alert')).toContainText('占用')
  await page.close()
  await leave(other)
  await enter(other, 'Lease')
  await leave(other)
})

async function exportFile(page, name, migration) {
  await page.evaluate(() => (globalThis.showSaveFilePicker = undefined))
  await selectWorld(page, name)
  await page.getByText('管理', { exact: true }).click()
  const checkbox = page.getByRole('checkbox')
  await expect(checkbox).not.toBeChecked()
  if (migration) await checkbox.check()
  const download = page.waitForEvent('download')
  await page.getByText('导出世界', { exact: true }).click()
  const file = await download
  expect(file.suggestedFilename()).toMatch(/\.cvworld$/)
  const buffer = readFileSync(await file.path())
  await page.getByRole('button', { name: '返回', exact: true }).click()
  return buffer
}
async function loadFile(page, buffer, migrate) {
  await page.locator('.home, .browser-menu').waitFor()
  if (await page.locator('.home').isVisible()) await openWorldList(page)
  await page.getByText('导入世界', { exact: true }).click()
  await page
    .locator('input[type=file]')
    .setInputFiles({ name: 'test.cvworld', mimeType: 'application/octet-stream', buffer })
  if (migrate) await page.getByRole('checkbox').check()
  await page.getByText(migrate ? '迁移原世界' : '创建独立副本', { exact: true }).click()
}
async function realmBytes(page, world) {
  return page.evaluate(async ({ id, save }) => {
    const dir = await navigator.storage.getDirectory()
    const handle = await dir.getFileHandle('craftverse-' + id + '-' + save.records.realm + '.dat')
    return (await handle.getFile()).text()
  }, world)
}
async function characterDatabase(page) {
  const { origins } = await page.context().storageState({ indexedDB: true })
  const origin = origins.find((o) => o.origin === new URL(page.url()).origin)
  return origin.indexedDB.find((db) => db.name === 'craftverse-identities')
}

// A world archive contains no character credentials. Bring the same test
// character separately to check the saved inventory on the second origin.
async function otherOrigin(browser, source, baseURL) {
  const url = baseURL.replace('127.0.0.1', 'localhost')
  const page = await browser.newPage({
    locale: 'zh-CN',
    storageState: {
      cookies: [],
      origins: [
        {
          origin: new URL(url).origin,
          localStorage: [],
          indexedDB: [await characterDatabase(source)],
        },
      ],
    },
  })
  await page.route('**/*', (route) =>
    route.continue({ url: route.request().url().replace('localhost', '127.0.0.1') }),
  )
  await page.goto(url)
  return page
}

async function workshopFixture(page, survival = false) {
  await ensureCharacter(page)
  const db = await characterDatabase(page)
  const key = db.stores[0].records.find((record) => record.key === 'active').value
  // Bind the frozen player bytes to this test's character, leaving the
  // workshop and terrain data unchanged.
  const original = readFileSync('tests/fixtures/workshop-v12.cvworld')
  const end = 4 + original.readUInt32BE(0)
  const envelope = JSON.parse(original.subarray(4, end))
  const world = JSON.parse(envelope.head)
  if (survival) world.mode = 'survival'
  const player = 'player/' + key
  const bytes = original.subarray(end + 4, end + 4 + original.readUInt32BE(end)).toString()
  const hash = (id) =>
    createHash('sha256')
      .update(JSON.stringify([world.id, id, bytes]))
      .digest('hex')
  const { 'player/local': previous, ...rest } = world.save.records
  expect(previous).toBe(hash('player/local'))
  world.save.records = { [player]: hash(player), ...rest }
  envelope.head = JSON.stringify(world)
  delete envelope.checksum
  envelope.checksum = createHash('sha256').update(JSON.stringify(envelope)).digest('hex')
  const frame = Buffer.from(JSON.stringify(envelope))
  const length = Buffer.alloc(4)
  length.writeUInt32BE(frame.length)
  return { world, file: Buffer.concat([length, frame, original.subarray(end)]) }
}

test('v12 survival keeps its workshop and pre-vitals rules after migration', async ({ page }) => {
  await page.goto('./')
  const { world, file } = await workshopFixture(page, true)
  await loadFile(page, file, true)
  await expect(page.locator('li')).toContainText(world.name)
  const before = await header(page, world.name)
  // Fail validation after import but before the first save. No new package
  // lock or replacement player may be published until the record is repaired.
  await page.evaluate(
    async ({ id, hash }) => {
      const dir = await navigator.storage.getDirectory()
      const file = await dir.getFileHandle('craftverse-' + id + '-' + hash + '.dat')
      const original = await (await file.getFile()).text()
      const write = async (text) => {
        const out = await file.createWritable()
        await out.write(text)
        await out.close()
      }
      globalThis.undoDamage = () => write(original)
      await write(original + ' ')
    },
    { id: before.id, hash: before.save.records[playerKey(before)] },
  )
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'failed', { timeout: 15000 })
  await leave(page)
  expect(await header(page, world.name)).toEqual(before)
  await page.evaluate(() => globalThis.undoDamage())
  await enter(page, world.name)
  await leave(page)
  const saved = await header(page, world.name)
  const player = await localPlayer(page, saved)
  expect(player.workshop.life).toBeUndefined()
  expect(player.workshop.chest[0].durability).toBe(42)
  expect(player.slots[7]).toBe('craftverse:item:slate')
  const pins = JSON.parse(readFileSync('tests/fixtures/save-packs.json'))
  expect(JSON.parse(saved.save.lock).packages.map((p) => p.digest)).toEqual([pins.P08])
  await page.reload()
  await enter(page, world.name)
  await expect(page.locator('.vitals, .route')).toHaveCount(0)
  await page.keyboard.press('e')
  await expect(page.locator('.backpack .cell').nth(4)).toHaveAccessibleName(/木板 × 4/)
})

test('frozen v12 workshop survives migration, OPFS reload and a second origin', async ({
  page,
  baseURL,
  browser,
}) => {
  test.setTimeout(90000)
  const name = 'Workshop v12'
  await page.goto('./')
  const { file: original } = await workshopFixture(page)
  await loadFile(page, original.subarray(0, -1), true)
  await expect(page.getByRole('alert')).toContainText('损坏')
  await page.getByText('取消').click()
  await expect(page.locator('li')).toHaveCount(0)
  await loadFile(page, original, true)
  await expect(page.locator('li')).toContainText(name)
  const world = await header(page, name)
  expect(world.id).toBe('b6dbc68f-fa30-4172-aecf-b26745d96ced')
  const player = await localPlayer(page, world)
  expect(player.workshop.kiln.elapsed).toBe(24)
  await page.reload()
  const scene = await enter(page, name)
  await expect(scene).toHaveAttribute('data-target', '-2037,100,-1016,-1,0,0')
  await expect(page.locator('.hotbar [aria-current=true]')).toHaveText('8')
  await expect(page.locator('.hotbar strong')).toHaveText('石板')
  await page.keyboard.press('e')
  const bag = page.locator('.backpack .cell')
  await expect(bag.nth(4)).toHaveAccessibleName(/木板 × 4/)
  await expect(bag.nth(5)).toHaveAccessibleName(/耐久 16/)
  await expect(page.locator('.chest .cell').first()).toHaveAccessibleName(/耐久 42/)
  await page.keyboard.press('Escape')
  await expect(page.locator('.firing')).toBeVisible()
  await expect(page.locator('.firing')).toBeHidden({ timeout: 15000 })
  await page.keyboard.press('e')
  await expect(page.locator('.collect')).toHaveText('取出 红砖 × 1', { timeout: 10000 })
  await page.locator('.collect').click()
  await expect(page.locator('.collect')).toBeDisabled()
  await expect(bag.nth(2)).toHaveAccessibleName(/红砖 × 1/)
  await page.keyboard.press('Escape')
  await leave(page)
  const exported = await exportFile(page, name, true)
  const other = await otherOrigin(browser, page, baseURL)
  try {
    await loadFile(other, exported, true)
    await expect(other.locator('li')).toContainText(name)
    const restored = await header(other, name)
    expect(restored.id).toBe(world.id)
    const next = await localPlayer(other, restored)
    expect(next.slots[7]).toBe('craftverse:item:slate')
    expect(next.selected).toBe(7)
    expect(JSON.parse(restored.save.lock).packages[0].digest).toMatch(/^[0-9a-f]{64}$/)
    expect(JSON.parse(restored.save.recipe).instance).toBe('craftverse:world:overworld')
    expect(next.workshop.kiln.slots).toEqual([{ item: 'craftverse:item:soil', count: 7 }, null])
    expect(next.workshop.kiln.output).toBeNull()
    expect(next.backpack[2]).toEqual({ item: 'craftverse:item:brick', count: 1 })
    const target = await enter(other, name)
    await expect(target).toHaveAttribute('data-target', '-2037,100,-1016,-1,0,0')
    await expect(other.locator('.hotbar strong')).toHaveText('石板')
    await other.keyboard.press('9')
    await expect(other.locator('.hotbar strong')).toHaveText('灯')
    await other.keyboard.press('e')
    await expect(other.locator('.collect')).toBeDisabled()
    await expect(other.locator('.backpack .cell').nth(2)).toHaveAccessibleName(/红砖 × 1/)
  } finally {
    await other.close()
  }
})

test('cvworld crosses origins and profiles with live edits, hotbar, entities and travel', async ({
  page,
  baseURL,
  browser,
}) => {
  test.setTimeout(90000)
  let url
  page.on('worker', (worker) => {
    if (worker.url().includes('save.worker')) url = worker.url()
  })
  await simulateLock(page)
  await page.goto('./')
  const canvas = await create(page, 'Carry', '42')
  await page.keyboard.press('9')
  await canvas.click()
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.keyboard.press('Escape')
  const before = await state(canvas)
  await leave(page)
  const world = await header(page, 'Carry')
  const realm = probe('write', world.id, 0)
  const backpack = [
    { item: 'craftverse:item:bricks', count: 33 },
    null,
    { item: 'craftverse:item:pick', count: 1, durability: 42 },
  ]
  await publishRealm(page, url, world, realm.toString('base64'), {
    ...(await localPlayer(page, world)),
    backpack,
  })
  const migration = await exportFile(page, 'Carry', true)
  const share = await exportFile(page, 'Carry', false)
  expect(share.toString()).not.toContain('backpack')
  await loadFile(page, share, false)
  await expect(page.locator('li')).toHaveCount(2)
  const copy = await header(page, 'Carry (2)')
  expect(copy.id).not.toBe(world.id)
  expect(Object.keys(copy.save.records).some((k) => k.startsWith('player/'))).toBe(false)
  probe('read', copy.id, 0, Buffer.from(await realmBytes(page, copy), 'base64'))
  const other = await otherOrigin(browser, page, baseURL)
  try {
    await loadFile(other, migration.subarray(0, -1), true)
    await expect(other.getByRole('alert')).toContainText('损坏')
    await other.getByText('取消').click()
    await expect(other.locator('li')).toHaveCount(0)
    await loadFile(other, migration, true)
    await expect(other.locator('li')).toContainText('Carry')
    const restored = await header(other, 'Carry')
    expect(restored.id).toBe(world.id)
    expect((await localPlayer(other, restored)).backpack).toEqual(backpack)
    const bytes = Buffer.from(await realmBytes(other, restored), 'base64')
    expect(bytes).toEqual(realm)
    probe('read', world.id, 0, bytes)
    const scene = await enter(other, 'Carry')
    await expect.poll(() => state(scene)).toEqual(before)
    await expect(other.locator('.hotbar strong')).toHaveText('荧石')
    await other.keyboard.press('3')
    await leave(other)
    expect((await localPlayer(other, await header(other, 'Carry'))).backpack).toEqual(backpack)
    await loadFile(other, migration, true)
    await expect(other.getByRole('alert')).toContainText('目标已有')
    await other.getByText('取消').click()
    await expect(other.locator('li')).toHaveCount(1)
  } finally {
    await other.close()
  }
})

test('cvworld sharing removes public key bindings and keeps same-name originals', async ({
  page,
}) => {
  test.setTimeout(60000)
  await simulateLock(page)
  await page.goto('./')
  const button = (name) => page.getByRole('button', { name, exact: true })
  await button('登录').click()
  await button('创建角色').click()
  await page.getByLabel('昵称').fill('SecretProfile')
  await page.getByLabel('本地口令').fill('secret-test-passphrase')
  await page.getByLabel('确认口令').fill('secret-test-passphrase')
  await button('保存').click()
  await expect(page.locator('.card[data-current=true]')).toContainText('SecretProfile')
  await button('返回').click()
  await create(page, 'Public', '42')
  await page.keyboard.press('9')
  await leave(page)
  const original = await header(page, 'Public')
  const key = Object.keys(original.save.records).find((k) => k.startsWith('player/'))
  expect(key).toMatch(/^player\/[a-zA-Z0-9_-]{43}$/)
  const share = await exportFile(page, 'Public', false)
  const privateFile = await exportFile(page, 'Public', true)
  for (const bytes of [share, privateFile])
    expect(bytes.toString()).not.toMatch(
      /SecretProfile|secret-test-passphrase|privateKey|sealed|sessionToken|admin/,
    )
  expect(share.toString()).not.toContain(original.id)
  expect(share.toString()).not.toContain(key)
  expect(privateFile.toString()).toContain(key)
  await loadFile(page, share, false)
  await expect(page.locator('li')).toHaveCount(2)
  const copy = await header(page, 'Public (2)')
  expect(copy.id).not.toBe(original.id)
  expect(Object.keys(copy.save.records)).toEqual(
    Object.keys(original.save.records).filter((k) => k === 'simulation'),
  )
  expect(await header(page, 'Public')).toEqual(original)
  const canvas = await enter(page, 'Public (2)')
  await canvas.click()
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(canvas).toHaveAttribute('data-edits', '1')
  await page.keyboard.press('Escape')
  await leave(page)
  const edited = await header(page, 'Public (2)')
  expect(edited.id).toBe(copy.id)
  expect(Object.keys(edited.save.records).some((key) => key.startsWith('surface/'))).toBe(true)
  expect(await header(page, 'Public')).toEqual(original)
})

test('missing package never rewrites a world and restoring its lock recovers it', async ({
  page,
}) => {
  await page.goto('./')
  await create(page, 'Locked', '42')
  await leave(page)
  const original = await header(page, 'Locked')
  const save = async (data) =>
    page.evaluate(async (data) => {
      const dir = await navigator.storage.getDirectory()
      const stream = await (
        await dir.getFileHandle('craftverse-' + data.id + '.json')
      ).createWritable()
      await stream.write(JSON.stringify(data))
      await stream.close()
    }, data)
  const bad = structuredClone(original)
  const lock = JSON.parse(bad.save.lock)
  lock.packages[0].digest = 'a'.repeat(64)
  bad.save.lock = JSON.stringify(lock)
  await save(bad)
  await selectWorld(page)
  await page.getByText('进入', { exact: true }).click()
  await expect(page.getByRole('alert')).toContainText('必需扩展')
  await leave(page)
  expect(await header(page, 'Locked')).toEqual(bad)
  await save(original)
  await enter(page, 'Locked')
  await leave(page)
})
