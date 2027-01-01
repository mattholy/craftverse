import { expect as assertions } from '@playwright/test'
import { ensureCharacter } from '../tests/play-helpers.js'

const expect = assertions.configure({ timeout: 18000 })

export async function isolated(form, dest) {
  const view = form.locator('.replica')
  await expect(view).toHaveAttribute('data-scope', 'craftverse:world:' + dest)
  await expect(view.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
  await expect(view).toHaveAttribute('data-peers', '0')
  await expect(view).toHaveAttribute('data-far', '0')
}

export async function separate(a, b, travel, companions) {
  for (const form of [a, b]) {
    await expect(form.locator('.replica')).toHaveAttribute('data-peers', String(companions))
  }
  await Promise.all([travel(a, 'end'), travel(b, 'nether')])
  await isolated(a, 'end')
  await isolated(b, 'nether')
}

export async function roomTravel({ origin, invitation, guest, admit, travel }) {
  const browser = guest.page().context().browser()
  const other = await browser.newContext({ baseURL: origin, locale: 'en-US' })
  try {
    const page = await other.newPage()
    await page.goto(origin + '/')
    await expect(page.locator('footer')).toHaveAttribute('data-state', 'ready')
    await ensureCharacter(page)
    await page.getByRole('button', { name: 'Multiplayer', exact: true }).click()
    await page.getByRole('button', { name: 'Friend room' }).click()
    const form = page.locator('.invitation')
    async function join() {
      await form.getByLabel('Invitation code').fill(invitation)
      await form.locator('input[type=password]').fill('world fixture only')
      await form.getByRole('button', { name: 'Join room' }).click()
      await admit.getByText('允许建造').click({ timeout: 20000 })
      await expect(form.locator('li')).toHaveCount(3)
    }
    await join()
    await separate(guest, form, travel, 2)
    await form.getByRole('button', { name: 'Leave room' }).click()
    await expect(guest.locator('li')).toHaveCount(2)
    await join()
    await isolated(form, 'nether')
    await isolated(guest, 'end')
    await form.getByRole('button', { name: 'Leave room' }).click()
    await expect(guest.locator('li')).toHaveCount(2)
    console.log(
      'Room guests travelled together, rejoined in separate dimensions and saw no remote peers',
    )
  } finally {
    await other.close()
  }
}
