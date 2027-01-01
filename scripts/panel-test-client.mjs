import { createInterface } from 'node:readline'
import { randomBytes } from 'node:crypto'
import assert from 'node:assert/strict'

// Only temporary test worlds. Never print bootstrap secrets, cookies or MCP tokens.
export async function panelClient(host, first = true) {
  const lines = createInterface({ input: host.stdout })
  const output = lines[Symbol.asyncIterator]()
  const line = async () => {
    const item = await output.next()
    if (item.done) throw new Error('Server stopped during startup')
    return item.value
  }
  const game = (await line()).match(/https:\/\/[^ ]+#[a-f0-9]{64}/)[0]
  await line()
  const origin = (await line()).match(/https?:\/\/127\.0\.0\.1:\d+/)[0]
  const initial = first ? (await line()).match(/[\w-]{43}/)[0] : undefined
  let cookie = ''
  const request = async (action, body = {}, headers = {}) =>
    fetch(origin + '/api/' + action, {
      method: 'POST',
      headers: { Origin: origin, 'Content-Type': 'application/json', Cookie: cookie, ...headers },
      body: JSON.stringify(body),
      signal: AbortSignal.timeout(15000),
    })
  const events = (headers = {}) =>
    fetch(origin + '/api/events', {
      headers: { Origin: origin, Cookie: cookie, ...headers },
      signal: AbortSignal.timeout(15000),
    })
  const api = async (action, body = {}) => {
    const response = await request(action, body)
    assert.equal(response.status, 200, action + ' ' + response.status)
    if (response.headers.has('set-cookie')) {
      const raw = response.headers.get('set-cookie')
      assert.ok(raw.includes('HttpOnly') && raw.includes('SameSite=Strict'))
      cookie = raw.split(';')[0]
    }
    return action === 'export' ? Buffer.from(await response.arrayBuffer()) : response.json()
  }
  const bootstrap = async () => {
    assert.equal((await api('login', { password: initial })).state, 'change')
    assert.equal((await request('status')).status, 403)
    assert.equal((await request('token', { enabled: true })).status, 403)
    const password = randomBytes(24).toString('hex')
    assert.equal((await api('password', { password })).state, 'ready')
    return password
  }
  return { game, origin, initial, api, request, events, bootstrap }
}
