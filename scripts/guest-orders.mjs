import { expect as assertions } from '@playwright/test'

const expect = assertions.configure({ timeout: 15000 })

// Replace just the next user intent. The normal replica supplies its serial,
// tick and scope, then both transports deliver and acknowledge it as usual.
async function rejected(form, action, expected) {
  const view = form.locator('.replica')
  await expect(view.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
  const last = Number(await view.getAttribute('data-last'))
  const bag = await view.locator('.bag').innerText()
  const sum = await view.getAttribute('data-sum')
  await form.page().evaluate((action) => {
    const encode = JSON.stringify
    JSON.stringify = function (value, ...args) {
      if (value?.action === 'strike' && value.scope && value.n) {
        JSON.stringify = encode
        return encode({ ...value, action })
      }
      return encode(value, ...args)
    }
  }, action)
  await view.locator('.actions button').first().click()
  await expect(view).toHaveAttribute('data-last', String(last + 1))
  await expect(view.locator('.receipt')).toHaveAttribute('data-result', expected)
  await expect(view.locator('.bag')).toHaveText(bag)
  await expect(view).toHaveAttribute('data-sum', sum)
}

export async function rejectedOrders(form) {
  const aim = { yaw: 0, pitch: -0.48 }
  await rejected(form, { game: { verb: 'strike', slot: 0, ...aim } }, 'rejected')
  await rejected(form, { game: { recipe: 'fake:recipe:free' } }, 'rejected')
  await rejected(form, { game: { verb: 'trade', slot: 99, ...aim } }, 'rejected')
  await rejected(form, { edit: { place: false, item: '', target: [0, 0, 0, 0, 0, 0] } }, 'stale')
  console.log(
    'Host refused invalid strike, recipe, trade and stale dig without changing inventory or surface',
  )
}

export async function coastOrders(form, dig) {
  const view = form.locator('.replica')
  await expect(view).toHaveAttribute('data-sum', /^\d+$/)
  // This flat fixture fills the 19 × 19 subscription. Earlier packets can
  // contain a partially streamed surface, depending on owner render timing.
  await expect(view.locator('canvas')).toHaveAttribute('data-tiles', '361')
  const before = await view.getAttribute('data-sum')
  await dig(form)
  await expect(view).toHaveAttribute('data-last', '1')
  await expect(view).not.toHaveAttribute('data-sum', before)
  await expect(view).toHaveAttribute('data-sum', /^\d+$/)
  await rejected(form, { game: { quick: ['backpack', 9999] } }, 'rejected')
  return [before, await view.getAttribute('data-sum')]
}
