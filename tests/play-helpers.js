import { expect } from '@playwright/test'
export async function start(page, peak = false) {
  await page.goto('./')
  await page.getByText('新建世界').click()
  await page.getByLabel('种子').fill(peak ? '0' : '42')
  if (peak) await page.getByLabel('优先在山峰出生').check()
  await page.getByText('创建', { exact: true }).click()
  await expect(page.getByRole('button', { name: '进入' })).toBeEnabled({ timeout: 15000 })
  await page.getByRole('button', { name: '进入' }).click()
  await expect(page.locator('.session')).toHaveAttribute('data-stage', 'playing', {
    timeout: 15000,
  })
  return page.locator('canvas')
}
// The macOS automation session can refuse lock even on a blank document.
export async function simulateLock(page) {
  await page.addInitScript(() => {
    const doc = globalThis.document
    function change(element) {
      Object.defineProperty(doc, 'pointerLockElement', { value: element, configurable: true })
      doc.dispatchEvent(new Event('pointerlockchange'))
    }
    globalThis.Element.prototype.requestPointerLock = async function () {
      change(this)
    }
    doc.exitPointerLock = () => change(null)
  })
}
