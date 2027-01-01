import { expect } from '@playwright/test'
import { simulateLock, start } from './play-helpers.js'

export async function simulatePanelPad(page) {
  await page.addInitScript(() => {
    Object.defineProperty(navigator, 'getGamepads', {
      value: () => [
        {
          connected: true,
          index: 0,
          id: 'Standard Gamepad',
          mapping: 'standard',
          axes: [0, 0, 0, 0],
          buttons: Array.from({ length: 16 }, (_, i) => ({ pressed: i === globalThis.panelPad })),
        },
      ],
    })
  })
  return (key) =>
    page.evaluate(async (key) => {
      const frame = () => new Promise((resolve) => globalThis.requestAnimationFrame(resolve))
      await frame()
      globalThis.panelPad = key
      await frame()
      await frame()
      globalThis.panelPad = -1
      await frame()
    }, key)
}

export async function checkBlockPanels(page, localPack) {
  await simulateLock(page)
  const pad = await simulatePanelPad(page)
  await page.setViewportSize({ width: 1280, height: 800 })
  const canvas = await start(page)
  await page.keyboard.press('e')
  await page.locator('.search-tab').click()
  const devices = [
    ['crafting_table', 'crafting', 9],
    ['chest', 'storage', 27],
    ['furnace', 'processing', 2],
  ]
  for (const [index, [id]] of devices.entries()) {
    await page.getByRole('textbox').fill('craftverse:item:' + id)
    await page
      .locator('.choices button')
      .first()
      .press(String(index + 1))
  }
  await page.keyboard.press('Escape')
  const place = () => page.mouse.click(640, 400, { button: 'right' })
  await canvas.click()
  for (const [index, [id, kind, count]] of devices.entries()) {
    await page.keyboard.press(String(index + 1))
    await place()
    await expect(canvas).toHaveAttribute('data-edits', String(index * 2 + 1))
    const target = await canvas.getAttribute('data-target')
    await place()
    const panel = page.locator(`[data-block-panel="${kind}"]`)
    await expect(panel).toHaveAttribute('data-block', 'craftverse:block:' + id)
    await expect(panel.locator('[data-panel-group="workspace"] .slot')).toHaveCount(count)
    await expect(panel.locator('[data-panel-group="bar"] .slot')).toHaveCount(9)
    await expect(panel.locator('[data-panel-group="bar"] .slot').first()).toHaveAttribute(
      'title',
      /工作台/,
    )
    await expect(panel.getByRole('button')).toHaveCount(1)
    await expect(panel.getByRole('button')).toBeFocused()
    await expect(panel).toContainText('只读')
    expect(await panel.evaluate((el) => el.classList.contains('sheet'))).toBe(localPack)
    if (kind === 'processing') {
      for (const role of ['meter', 'progressbar']) {
        const gauge = panel.getByRole(role)
        await expect(gauge).toHaveAttribute('aria-valuenow', '0')
        expect(
          await gauge
            .locator('i')
            .evaluate((el) =>
              globalThis.getComputedStyle(el).backgroundImage.includes('data:image/png'),
            ),
        ).toBe(localPack)
      }
    }
    if (localPack) {
      expect(
        await panel.evaluate((el) =>
          [null, '::before', '::after'].some((pseudo) =>
            globalThis.getComputedStyle(el, pseudo).backgroundImage.includes('data:image/png'),
          ),
        ),
      ).toBe(true)
    }
    await page.keyboard.press('w')
    await expect(canvas).toHaveAttribute('data-target', target)
    await expect(canvas).toHaveAttribute('data-edits', String(index * 2 + 1))
    if (index === 0) await page.keyboard.press('Escape')
    if (index === 1) await panel.getByRole('button').click()
    if (index === 2) await page.keyboard.press('e')
    await expect(panel).toHaveCount(0)
    await expect(page.locator('.session')).toHaveAttribute('data-paused', 'false')
    await page.keyboard.press('r')
    await expect(panel).toBeVisible()
    await page.keyboard.press('Escape')
    await canvas.click()
    await canvas.click()
    await expect(canvas).toHaveAttribute('data-edits', String(index * 2 + 2))
  }
  // Normal use was consumed, but a held block and crouch place against the same face.
  await page.keyboard.press('1')
  await place()
  await expect(canvas).toHaveAttribute('data-edits', '7')
  await pad(6)
  const crafting = page.locator('[data-block-panel="crafting"]')
  await expect(crafting).toBeVisible()
  await pad(1)
  await expect(crafting).toHaveCount(0)
  await expect(canvas).toHaveAttribute('data-edits', '7')
  await canvas.click()
  await page.keyboard.down('Control')
  await place()
  await expect(canvas).toHaveAttribute('data-edits', '8')
  await page.keyboard.up('Control')
  await expect(page.locator('[data-block-panel]')).toHaveCount(0)
}
