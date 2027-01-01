import { expect } from '@playwright/test'
import { openPause, start, selectWorld } from './play-helpers.js'

export async function header(page, name) {
  return page.evaluate(async (name) => {
    const dir = await navigator.storage.getDirectory()
    for await (const [file, handle] of dir.entries()) {
      if (!file.endsWith('.json')) continue
      const world = JSON.parse(await (await handle.getFile()).text())
      if (name === undefined || world.name === name) return world
    }
    throw new Error()
  }, name)
}
export function playerKey(world) {
  const keys = Object.keys(world.save.records).filter((key) => key.startsWith('player/'))
  expect(keys).toHaveLength(1)
  return keys[0]
}
export async function localPlayer(page, world) {
  return page.evaluate(
    async ({ id, hash }) => {
      const dir = await navigator.storage.getDirectory()
      const handle = await dir.getFileHandle('craftverse-' + id + '-' + hash + '.dat')
      return JSON.parse(await (await handle.getFile()).text())
    },
    { id: world.id, hash: world.save.records[playerKey(world)] },
  )
}
export async function publishRecords(page, workerUrl, world, changes) {
  const next = await page.evaluate(
    async ({ workerUrl, world, changes }) => {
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
            changes,
          })
        })
      } finally {
        worker.terminate()
      }
    },
    { workerUrl, world, changes },
  )
  expect(next.revision).toBe(world.save.revision + 1)
}

// Restore a recorded observation point without changing the world's spawn rules.
export async function resumeAtSummit(page, flyingFrom) {
  const canvas = await start(page, '14')
  const saving = page.waitForEvent('worker', (worker) => worker.url().includes('save.worker'))
  await page.keyboard.press('9')
  await openPause(page)
  await page.getByRole('button', { name: /返回主菜单/ }).click()
  await expect(page.locator('.home')).toBeVisible()
  const world = await header(page)
  const player = await localPlayer(page, world)
  const body = JSON.parse(player.body)
  body.base = flyingFrom ?? [5487, 2577, -20826]
  if (flyingFrom) {
    body.flying = true
    body.grounded = false
    body.vertical = 0
  }
  player.body = JSON.stringify(body)
  await publishRecords(page, (await saving).url(), world, {
    [playerKey(world)]: JSON.stringify(player),
  })
  await selectWorld(page)
  await page.getByText('进入', { exact: true }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  return canvas
}
