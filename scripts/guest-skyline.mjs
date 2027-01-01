import { expect as assertions } from '@playwright/test'
import { ensureCharacter } from '../tests/play-helpers.js'

const expect = assertions.configure({ timeout: 18000 })

// A second key builds outside the stationary observer's near subscription.
// The observer must see the change and its removal despite delayed/lost poses.
export async function skyline(observer, origin, address, admit) {
  const room = Boolean(admit)
  const view = observer.locator('.replica')
  const context = await observer
    .page()
    .context()
    .browser()
    .newContext({ baseURL: origin, locale: 'en-US' })
  try {
    await observer.page().evaluate(() => {
      globalThis.weak = true
    })
    const page = await context.newPage()
    await page.goto(origin + '/?profile=coast')
    await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
    await ensureCharacter(page)
    await page.getByRole('button', { name: 'Multiplayer', exact: true }).click()
    if (room) await page.getByRole('button', { name: 'Friend room' }).click()
    const form = page.locator(room ? '.invitation' : '.server')
    await form.getByLabel(room ? 'Invitation code' : 'Local server address').fill(address)
    await form.locator('input[type=password]').fill('world fixture only')
    await form.getByRole('button', { name: room ? 'Join room' : 'Join server' }).click()
    if (room) await admit.getByText('允许建造').click({ timeout: 20000 })
    const builder = form.locator('.replica')
    await expect(builder.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
    await expect(view).toHaveAttribute('data-far', /^[1-9]/)
    const sum = await view.getAttribute('data-sum')
    const far = await view.getAttribute('data-horizon')
    const z = async () => Number((await builder.getAttribute('data-eye')).split(',')[2])
    const start = await z()
    await builder.locator('canvas').focus()
    await page.keyboard.down('KeyD')
    await expect.poll(z, { intervals: [80] }).toBeGreaterThan(start + 14)
    await page.keyboard.up('KeyD')
    const tick = Number(await builder.getAttribute('data-tick'))
    await expect
      .poll(async () => Number(await builder.getAttribute('data-tick')))
      .toBeGreaterThan(tick + 9)
    await expect(view.locator('.network')).toHaveAttribute('data-loss', /^[1-9]/)
    for (const [label, n] of [
      ['Place', 1],
      ['Dig', 2],
    ]) {
      await builder.getByRole('button', { name: label, exact: true }).click()
      await expect(builder).toHaveAttribute('data-last', String(n))
      await expect(builder.locator('.receipt')).toHaveAttribute('data-result', 'ok')
      if (n === 1) await expect(view).not.toHaveAttribute('data-horizon', far)
      else await expect(view).toHaveAttribute('data-horizon', far)
      await expect(view).toHaveAttribute('data-far', /^[1-9]/)
      await expect(view).toHaveAttribute('data-sum', sum)
    }
    await form.getByRole('button', { name: room ? 'Leave room' : 'Leave server' }).click()
    await expect(observer.locator('li')).toHaveCount(room ? 2 : 1)
    console.log(
      room ? 'Room' : 'Dedicated',
      'distant edit and removal converged under loss, near subscription unchanged',
    )
  } finally {
    await context.close()
    await observer.page().evaluate(() => {
      globalThis.weak = false
    })
  }
}
