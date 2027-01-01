import { expect as assertions } from '@playwright/test'
import { openPause, openWorldList } from '../tests/play-helpers.js'

const expect = assertions.configure({ timeout: 20000 })

export async function checkRoomPath(guest, joinRoom) {
  const ops = []
  function record(req) {
    if (req.url().endsWith('/__cv_room')) ops.push(req.postDataJSON().op)
  }
  const { CV_RELAY, CV_TURN_URL } = process.env
  guest.page().on('request', record)
  try {
    process.env.CV_RELAY = '1'
    delete process.env.CV_TURN_URL
    await joinRoom()
    await expect(guest.getByRole('status')).toContainText(/unavailable/i)
    expect(ops).toEqual(['ice'])
    console.log('No TURN route: stopped at ICE before sending an offer')
  } finally {
    guest.page().off('request', record)
    for (const [key, value] of Object.entries({ CV_RELAY, CV_TURN_URL })) {
      if (value === undefined) delete process.env[key]
      else process.env[key] = value
    }
  }
}

export async function checkRoomPacks({ origin, recovered, guest, guestProfile, connect }) {
  await recovered.goto(origin + '/?profile=bay')
  await openWorldList(recovered)
  await recovered.getByText('新建世界').click()
  await recovered.getByLabel('世界名称').fill('bay')
  await recovered.getByLabel('种子').fill('42')
  await recovered.getByText('创建', { exact: true }).click()
  await expect(recovered.locator('.session')).toHaveAttribute('data-stage', 'playing')
  await openPause(recovered)
  await recovered.locator('.multiplayer-settings').click()
  await recovered.locator('.share').click()
  const code = await recovered.locator('.room-code').innerText()
  const admit = recovered.locator('.admit')
  async function refused(profile, message) {
    await guestProfile(profile)
    await connect(code)
    await expect(guest.getByRole('status')).toContainText(message)
    await expect(admit).toHaveCount(0)
    await expect(guest.locator('.replica')).toHaveCount(0)
  }
  await refused('missing', /pack/i)
  await refused('reverse', /mappings differ/i)
  // Simulate a single outdated client's manifest on the real control channel.
  await guest.page().evaluate(() => {
    const channel = globalThis.RTCDataChannel.prototype
    const original = channel.send
    channel.send = function (value) {
      if (this.label === 'control' && typeof value === 'string' && value.includes('"manifest"')) {
        channel.send = original
        const data = JSON.parse(value)
        data.manifest = (data.manifest[0] === 'A' ? 'B' : 'A') + data.manifest.slice(1)
        value = JSON.stringify(data)
      }
      return original.call(this, value)
    }
  })
  await refused('bay', /protocol version/i)
  await connect(code)
  await admit.getByText('允许建造').click({ timeout: 20000 })
  await expect(guest.locator('canvas')).toHaveAttribute('data-tiles', /^[1-9]/)
  await recovered.keyboard.press('Escape')
  await recovered.getByRole('button', { name: '保存并返回主菜单' }).click()
  await expect(guest.locator('.replica')).toHaveCount(0)
  console.log(
    'Room: missing dependency, reversed mapping and old protocol refused, matching add-on admitted',
  )
}
