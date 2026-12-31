import { execFileSync } from 'node:child_process'
import { test, expect, chromium } from '@playwright/test'
import { mkdtempDisposableSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { simulateLock } from './play-helpers.js'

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
test('a blocked worker cannot acknowledge an edit made during publication', async ({ page }) => {
  test.setTimeout(40000)
  await simulateLock(page)
  await page.goto('./')
  await create(page, 'Delayed', '42')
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
  const canvas = await enter(page, 'Delayed')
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
  expect(Object.keys(save.records)).toHaveLength(2)
  const result = await state(canvas)
  await page.reload()
  const restored = await enter(page, 'Delayed')
  await expect.poll(() => state(restored)).toEqual(result)
})
test('failed exit stays paused and can retry in the current language', async ({ page }) => {
  await page.goto('./')
  await create(page, 'Retry', '42')
  const canvas = await enter(page, 'Retry')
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
  await expect(page.locator('.hotbar strong')).toHaveText('灯')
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
  await expect(page.locator('.hotbar strong')).toHaveText('灯')
})

test('manual save restores both sides of a chunk seam, camera and custom hotbar', async ({
  page,
}) => {
  test.setTimeout(60000)
  await simulateLock(page)
  await page.goto('./')
  await create(page, 'Seam', '42')
  const canvas = await enter(page, 'Seam')
  await page.keyboard.press('8')
  await page.keyboard.press('e')
  await page.getByRole('button', { name: '石板' }).click()
  await canvas.click()
  await page.keyboard.press('f')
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
    globalThis.dispatchEvent(
      new globalThis.MouseEvent('mousemove', { movementY: 600, movementX: 10 }),
    )
    const edits = []
    for (const goal of [seam - 0.95, seam + 0.05]) {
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
  await expect(page.locator('.hotbar strong')).toHaveText('石板')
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
  for (const hit of hits)
    expect(regions.flat()).toContainEqual([hit.split(',').slice(0, 3).map(Number), null])
})

// Exercise the exact Worker emitted by Vite with the engine's optional full
// archive, then check the live journal and the decoded Rust session separately.
async function header(page, name) {
  return page.evaluate(async (name) => {
    const dir = await navigator.storage.getDirectory()
    for await (const [file, handle] of dir.entries()) {
      if (!file.endsWith('.json')) continue
      const world = JSON.parse(await (await handle.getFile()).text())
      if (world.name === name) return world
    }
    throw new Error()
  }, name)
}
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
async function publishRealm(page, workerUrl, world, realm) {
  const next = await page.evaluate(
    async ({ workerUrl, world, realm }) => {
      const worker = new globalThis.Worker(workerUrl, { type: 'module' })
      const dir = await navigator.storage.getDirectory()
      try {
        return await new Promise((resolve, reject) => {
          worker.onmessage = (e) => resolve(e.data)
          worker.onerror = reject
          worker.postMessage({
            world,
            dir,
            base: world.save,
            recipe: world.save.recipe,
            changes: { realm },
          })
        })
      } finally {
        worker.terminate()
      }
    },
    { workerUrl, world, realm },
  )
  expect(next.revision).toBe(world.save.revision + 1)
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
        await create(page, name, '42')
        const canvas = await enter(page, name)
        const origin = await state(canvas)
        if (slot) expect(origin).toEqual(saved[0].origin)
        await canvas.click()
        await page.keyboard.press(slot ? '9' : '8')
        await page.mouse.click(640, 360, { button: slot ? 'right' : 'left' })
        await expect(canvas).toHaveAttribute('data-edits', '1')
        await page.keyboard.press('f')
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
      await page.locator('li').filter({ hasText: names[0] }).getByText('进入').click()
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
    await button('创建身份').click()
    await page.getByLabel('昵称').fill('River')
    await page.getByLabel('本地口令').fill('opfs fixture only')
    await page.getByLabel('确认口令').fill('opfs fixture only')
    await button('保存').click()
    await expect(page.locator('.card')).toContainText('River')
    await button('返回').click()
  }
  await button('本地身份').click()
  await identity()
  await create(page, 'Shared', '42')
  const first = await enter(page, 'Shared')
  const start = await state(first)
  await first.click()
  await page.keyboard.press('9')
  await page.mouse.click(640, 360, { button: 'right' })
  await expect(first).toHaveAttribute('data-edits', '1')
  const edited = await state(first)
  expect(edited[1]).not.toBe(start[1])
  await page.keyboard.press('f')
  await page.keyboard.down('Space')
  await expect.poll(async () => (await state(first))[0]).not.toBe(start[0])
  await page.keyboard.up('Space')
  await page.keyboard.press('Escape')
  const saved = await state(first)
  await leave(page)
  const menu = page.getByRole('button', { name: /身份 · River/ })
  await menu.click()
  await identity()
  const second = await enter(page, 'Shared')
  await expect.poll(() => state(second)).toEqual(edited)
  await expect(page.locator('.hotbar strong')).toHaveText('草方块')
  await page.keyboard.press('2')
  await leave(page)
  await menu.click()
  await button('切换').click()
  await button('返回').click()
  const original = await enter(page, 'Shared')
  await expect.poll(() => state(original)).toEqual(saved)
  await expect(page.locator('.hotbar strong')).toHaveText('灯')
  await leave(page)
  const { save } = await header(page, 'Shared')
  const keys = Object.keys(save.records).filter((k) => k.startsWith('player/'))
  expect(keys).toHaveLength(2)
  for (const k of keys) expect(k).toMatch(/^player\/[A-Za-z0-9_-]{43}$/)
})

test('a second tab cannot write until the first disappears', async ({ page, context }) => {
  await page.goto('./')
  await create(page, 'Lease', '42')
  await enter(page, 'Lease')
  const other = await context.newPage()
  await other.goto('./')
  await other.getByText('进入', { exact: true }).click()
  await expect(other.getByRole('alert')).toContainText('占用')
  await page.close()
  await leave(other)
  await enter(other, 'Lease')
  await leave(other)
})
