import { randomBytes } from 'node:crypto'
import type { Connect } from 'vite'

const id = () => randomBytes(18).toString('base64url')
interface Ticket {
  offer: string
  answer?: string
  expires: number
}
interface Room {
  owner: string
  expires: number
  seen: number
  tickets: Map<string, Ticket>
}
function sdp(value: unknown): value is string {
  return (
    typeof value === 'string' &&
    value.length <= 16384 &&
    value.startsWith('v=0\r\n') &&
    value.includes('\r\nm=application ') &&
    value.split('\r\n').every((line) => !line || /^[vostmacb]=[\x20-\x7e]+$/.test(line))
  )
}
// Local dev/preview only. No generic message forwarding or world storage.
export function broker() {
  const rooms = new Map<string, Room>()
  return (data: Record<string, unknown>, now = Date.now()) => {
    for (const [code, r] of rooms) {
      if (r.expires <= now || r.seen + 15000 <= now) rooms.delete(code)
      for (const [key, t] of r.tickets) if (t.expires <= now) r.tickets.delete(key)
    }
    const { op, code, owner, ticket, offer, answer } = data
    if (op === 'open' && rooms.size < 32) {
      const code = randomBytes(8).toString('hex')
      const room = { owner: id(), expires: now + 300000, seen: now, tickets: new Map() }
      rooms.set(code, room)
      return { code, owner: room.owner }
    }
    const r = typeof code === 'string' ? rooms.get(code) : undefined
    if (!r) return { error: 'expired' }
    if (op === 'offer' && sdp(offer)) {
      if (r.tickets.size >= 8) return { error: 'full' }
      const ticket = id()
      r.tickets.set(ticket, { offer, expires: now + 30000 })
      return { ticket }
    }
    const t = typeof ticket === 'string' ? r.tickets.get(ticket) : undefined
    if (op === 'wait' && t) {
      if (t.answer) r.tickets.delete(String(ticket))
      return { answer: t.answer }
    }
    if (owner !== r.owner) return { error: 'expired' }
    r.seen = now
    if (op === 'close') {
      rooms.delete(String(code))
      return {}
    }
    if (op === 'poll')
      return {
        offers: [...r.tickets]
          .filter(([, t]) => !t.answer)
          .map(([ticket, t]) => ({ ticket, offer: t.offer })),
      }
    if (op === 'answer' && t && !t.answer && sdp(answer)) {
      t.answer = answer
      return {}
    }
    return { error: 'expired' }
  }
}
export function signaling(server: { middlewares: Connect.Server }) {
  const exchange = broker()
  server.middlewares.use('/__cv_room', async (req, res) => {
    res.setHeader('Cache-Control', 'no-store')
    res.setHeader('Content-Type', 'application/json')
    try {
      const origin = new URL(req.headers.origin ?? '')
      if (
        req.method !== 'POST' ||
        origin.host !== (req.headers.host ?? req.headers[':authority']) ||
        !['127.0.0.1', 'localhost'].includes(origin.hostname) ||
        req.headers['content-type'] !== 'application/json'
      )
        throw new Error()
      let body = ''
      req.setEncoding('utf8')
      for await (const part of req) {
        body += part
        if (body.length > 20000) throw new Error()
      }
      const data = JSON.parse(body)
      const url = process.env.CV_TURN_URL
      if (data.op === 'ice') {
        res.end(
          JSON.stringify({
            iceServers: url
              ? [
                  {
                    urls: url,
                    username: process.env.CV_TURN_USER,
                    credential: process.env.CV_TURN_PASSWORD,
                  },
                ]
              : [],
            iceTransportPolicy: process.env.CV_RELAY === '1' ? 'relay' : 'all',
          }),
        )
        return
      }
      res.end(JSON.stringify(exchange(data)))
    } catch {
      res.statusCode = 400
      res.end('{}')
    }
  })
}
