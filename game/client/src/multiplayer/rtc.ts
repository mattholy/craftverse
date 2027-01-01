import { validChat } from './chat'
import { base64url } from 'jose'
import { delay, request } from './invite'
import { localClient, type Presence } from './transport'
import type { Host } from './room'
import { fingerprint } from '../identity/vault'
import { hostCatalog } from '../games'

const random = (n: number) => crypto.getRandomValues(new Uint8Array(n))
const unpack = (s: string, n: number) => {
  const result = new Uint8Array(base64url.decode(s))
  if (result.length !== n) throw new Error('cv:roomPath')
  return result
}
export class Pipe {
  readonly control: RTCDataChannel
  readonly chunks: RTCDataChannel
  readonly motion: RTCDataChannel
  readonly life = new AbortController()
  private queue: string[] = []
  private wake?: () => void
  private alive = 0
  private started = false
  private timer = window.setTimeout(() => this.close(), 45000)
  constructor(
    readonly pc: RTCPeerConnection,
    signal: AbortSignal,
  ) {
    signal.throwIfAborted()
    signal.addEventListener('abort', this.close, { once: true })
    this.life.signal.addEventListener('abort', () =>
      signal.removeEventListener('abort', this.close),
    )
    pc.onconnectionstatechange = () => {
      if (pc.connectionState === 'failed') this.close()
    }
    const channel = (id: number, name: string, ordered = true) => {
      const c = pc.createDataChannel(name, {
        id,
        negotiated: true,
        ordered,
        ...(!ordered ? { maxRetransmits: 0 } : {}),
      })
      c.onclose = this.close
      c.onerror = this.close
      return c
    }
    this.control = channel(0, 'control')
    this.chunks = channel(1, 'chunks')
    this.motion = channel(2, 'motion', false)
    this.control.onmessage = ({ data }) => {
      if (typeof data !== 'string' || data.length > 16384 || this.queue.length >= 64)
        return this.close()
      if (data === 'null') {
        this.alive = Date.now()
        return
      }
      this.queue.push(data)
      this.wake?.()
    }
  }
  close = () => {
    if (this.life.signal.aborted) return
    this.life.abort()
    clearTimeout(this.timer)
    this.pc.close()
    this.wake?.()
  }
  send(packet: unknown) {
    if (this.life.signal.aborted) return
    if (this.control.bufferedAmount > 65536) return this.close()
    this.control.send(JSON.stringify(packet))
  }
  // One ordered train at a time. Skip a generation instead of queuing behind a slow reader.
  bulk(payload: string) {
    if (payload.length > 262144 || this.chunks.bufferedAmount > 65536) return false
    for (let i = 0; i < payload.length; i += 8192) {
      this.chunks.send((i + 8192 >= payload.length ? '!' : '+') + payload.slice(i, i + 8192))
    }
    return true
  }
  receiveBulk(consume: (payload: string) => void) {
    let buffer = ''
    this.chunks.onmessage = ({ data }) => {
      if (typeof data !== 'string' || data.length > 8193 || !['!', '+'].includes(data[0]!))
        return this.close()
      buffer += data.slice(1)
      if (buffer.length > 262144) return this.close()
      if (data[0] === '!') {
        try {
          consume(buffer)
        } catch {
          this.close()
        }
        buffer = ''
      }
    }
  }
  async read() {
    if (!this.queue.length && !this.life.signal.aborted)
      await new Promise<void>((done) => {
        this.wake = done
      })
    this.life.signal.throwIfAborted()
    const line = this.queue.shift()
    if (!line) throw new Error('cv:roomPath')
    return JSON.parse(line)
  }
  async local() {
    await this.pc.setLocalDescription()
    const until = Date.now() + 5000
    while (this.pc.iceGatheringState !== 'complete' && Date.now() < until) {
      this.life.signal.throwIfAborted()
      await delay(50)
    }
    return this.pc.localDescription!.sdp
  }
  async ready() {
    while (![this.control, this.chunks, this.motion].every((c) => c.readyState === 'open')) {
      this.life.signal.throwIfAborted()
      await delay(50)
    }
    const stats = await this.pc.getStats()
    let path = ''
    stats.forEach((s) => {
      if (s.type === 'transport' && s.selectedCandidatePairId) {
        const pair = stats.get(s.selectedCandidatePairId)
        path =
          stats.get(pair.localCandidateId).candidateType +
          '/' +
          stats.get(pair.remoteCandidateId).candidateType
      }
    })
    return path
  }
  admitted() {
    if (this.started || this.life.signal.aborted) return
    this.started = true
    clearTimeout(this.timer)
    this.alive = Date.now()
    const heartbeat = setInterval(() => {
      if (Date.now() - this.alive > 10000) return this.close()
      this.send(null)
    }, 1500)
    this.life.signal.addEventListener('abort', () => clearInterval(heartbeat), { once: true })
  }
}
const denied = [
  'roomFull',
  'roomDenied',
  'roomExpired',
  'serverPacks',
  'serverVersion',
  'serverMapping',
  'joinDenied',
]
export async function joinRoom(code: string, signal: AbortSignal, guest: Presence) {
  if (!localClient()) throw new Error('cv:roomPath')
  const { catalog, itemNames } = await import('./catalog')
  const { manifest, selection } = await catalog(signal)
  guest.game.name = itemNames(selection)
  const pipe = new Pipe(new RTCPeerConnection(await request(signal, 'ice')), signal)
  try {
    const offer = await pipe.local()
    const { ticket } = await request(signal, 'offer', { code, offer })
    for (;;) {
      await delay(350)
      const { answer } = await request(pipe.life.signal, 'wait', { code, ticket })
      if (answer) {
        await pipe.pc.setRemoteDescription({ type: 'answer', sdp: answer })
        break
      }
    }
    const path = await pipe.ready()
    pipe.receiveBulk((data) => guest.game.bulk(data))
    pipe.motion.onmessage = ({ data }) => guest.game.motion(data)
    guest.game.drive = (packet) => {
      if (pipe.motion.bufferedAmount < 1024) pipe.motion.send(packet)
    }
    pipe.send({
      manifest: base64url.encode(manifest),
      takeover: guest.takeover,
      hello: base64url.encode(guest.identity.hello),
    })
    const check = (data: { error?: string }) => {
      if (data.error)
        throw new Error('cv:' + (denied.includes(data.error) ? data.error : 'roomPath'))
    }
    const info = await pipe.read()
    check(info)
    const proof = await guest.identity.prove(
      manifest.subarray(0, 2),
      unpack(info.pin, 32),
      unpack(info.nonce, 48),
    )
    guest.game.send = (packet) => pipe.send(JSON.parse(packet))
    pipe.send({ proof: base64url.encode(proof) })
    for (;;) {
      const data = await pipe.read()
      check(data)
      if (data.chat) guest.game.chat.receive(data.chat)
      if (data.receipt) guest.game.result(data.receipt, data.last)
      if (data.roster && Object.hasOwn(data.roster, info.self)) {
        pipe.admitted()
        guest.update(data.roster, info.self, info.world, path)
      }
    }
  } finally {
    pipe.close()
  }
}

export interface Applicant {
  name: string
  fingerprint: string
  decide: (allow: boolean, build?: boolean) => void
}
export interface RoomMember {
  id: string
  name: string
  fingerprint: string
  build: boolean
  setBuild: (allow: boolean) => void
}
export function serve(
  host: Host,
  signal: AbortSignal,
  review: (list: Applicant[]) => void,
  online: (members: RoomMember[]) => void,
) {
  if (!localClient()) throw new Error('cv:roomPath')
  const manifest = hostCatalog(host.play)
  const pin = random(32)
  const peers = new Map<string, { pipe: Pipe; id: string; member: RoomMember }>()
  const pending = new Set<Applicant>()
  let next = 1
  let negotiating = 0
  let interval = 0
  const pulse = setInterval(() => {
    interval++
    const { paused, yaw } = host.view()
    if (host.play.party_tick(paused)) host.dirty()
    for (const [key, { pipe, id }] of peers) {
      if (pipe.life.signal.aborted || pipe.motion.bufferedAmount > 2048) continue
      const pose = host.play.pose_for('player/' + key, id, yaw)
      if (pose) pipe.motion.send(pose)
      if (interval % 6 === 1 && pipe.chunks.bufferedAmount < 65536) {
        const data = host.play.patch_for('player/' + key, id)
        if (data) pipe.bulk(data)
      }
    }
  }, 50)
  signal.addEventListener('abort', () => clearInterval(pulse), { once: true })
  function speak(id: string, name: string, text: string) {
    const chat = { id, name, text }
    host.chat.receive(chat)
    for (const p of peers.values()) p.pipe.send({ chat })
  }
  host.chat.send = (text) => speak('0', host.character.name, text)
  function broadcast() {
    const roster: Record<string, string> = { '0': host.character.name }
    for (const p of peers.values()) roster[p.id] = p.member.name
    online([...peers.values()].map((p) => p.member))
    for (const p of peers.values()) p.pipe.send({ roster })
  }
  async function welcome(pipe: Pipe) {
    await pipe.ready()
    const { manifest: remote, hello, takeover } = await pipe.read()
    const offered = unpack(remote, 66)
    const difference = manifest.findIndex((b, i) => b !== offered[i])
    async function reject(error: string) {
      pipe.send({ error })
      await delay(200)
    }
    if (difference >= 0)
      return reject(
        difference < 2 ? 'serverVersion' : difference < 34 ? 'serverPacks' : 'serverMapping',
      )
    const bytes = new Uint8Array(base64url.decode(hello))
    const raw = bytes.slice(0, 32)
    const key = base64url.encode(raw)
    const name = new TextDecoder('utf8', { fatal: true }).decode(bytes.slice(33))
    if (bytes[32] !== bytes.length - 33 || !name.trim() || name.length > 32 || /\p{Cc}/u.test(name))
      return reject('joinDenied')
    const nonce = random(48)
    const id = String(next++)
    pipe.send({
      self: id,
      world: host.world,
      pin: base64url.encode(pin),
      nonce: base64url.encode(nonce),
    })
    const { proof } = await pipe.read()
    const publicKey = await crypto.subtle.importKey('raw', raw, 'Ed25519', false, ['verify'])
    const message = Uint8Array.of(
      ...new TextEncoder().encode('Craftverse/join/ed25519'),
      ...manifest.slice(0, 2),
      ...pin,
      ...nonce.slice(0, 16),
      1,
      ...raw,
      ...nonce.slice(16),
    )
    if (
      !(await crypto.subtle.verify('Ed25519', publicKey, unpack(proof, 64), message)) ||
      key === host.character.publicKey ||
      (peers.has(key) && takeover !== true)
    )
      return reject('joinDenied')
    if (!peers.has(key) && peers.size >= 7) return reject('roomFull')
    const short = await fingerprint(key)
    let build = false
    const allowed = await new Promise<boolean>((resolve) => {
      const timer = setTimeout(() => app.decide(false), 25000)
      const app: Applicant = {
        name,
        fingerprint: short,
        decide(allow, write = false) {
          build = write
          clearTimeout(timer)
          pending.delete(app)
          review([...pending])
          resolve(allow)
        },
      }
      pipe.life.signal.addEventListener('abort', () => app.decide(false), { once: true })
      pending.add(app)
      review([...pending])
    })
    if (!allowed) return reject('roomDenied')
    if (peers.has(key) && takeover !== true) return reject('joinDenied')
    if (!peers.has(key) && peers.size >= 7) return reject('roomFull')
    const saved = await host.guest(key)
    pipe.life.signal.throwIfAborted()
    // Loading a persisted player yields to other admissions.
    if (!peers.has(key) && peers.size >= 7) return reject('roomFull')
    if (
      (peers.has(key) && takeover !== true) ||
      !host.play.admit(host.world, 'player/' + key, id, saved, build)
    )
      return reject('joinDenied')
    pipe.life.signal.addEventListener('abort', () => host.play.depart('player/' + key, id), {
      once: true,
    })
    host.dirty()
    pipe.admitted()
    peers.get(key)?.pipe.close()
    let burst = 0
    pipe.motion.onmessage = ({ data }) => {
      const now = Math.floor(performance.now() / 50)
      if (typeof data === 'string' && now > burst && !pipe.life.signal.aborted) {
        burst = now
        host.play.drive('player/' + key, id, data)
      }
    }
    const member: RoomMember = {
      name,
      id,
      fingerprint: short,
      build,
      setBuild(allow) {
        // Old controls cannot change a replacement connection with the same key.
        if (signal.aborted || pipe.life.signal.aborted || peers.get(key)?.pipe !== pipe) return
        if (!host.play.set_member_build('player/' + key, id, allow)) return
        member.build = allow
        host.dirty()
        online([...peers.values()].map((p) => p.member))
      },
    }
    peers.set(key, { pipe, id, member })
    broadcast()
    let nextChat = 0
    try {
      for (;;) {
        const data = await pipe.read()
        if (pipe.life.signal.aborted) break
        if (validChat(data.say)) {
          if (Date.now() >= nextChat) {
            nextChat = Date.now() + 500
            speak(id, name, data.say)
          }
          continue
        }
        const receipt = host.play.order('player/' + key, id, JSON.stringify(data))
        host.dirty()
        pipe.send({ receipt, last: host.play.last_order('player/' + key, id) })
      }
    } finally {
      if (peers.get(key)?.pipe === pipe) peers.delete(key)
      broadcast()
    }
  }
  return async (offer: string) => {
    if (negotiating >= 12) throw new Error('cv:roomFull')
    const pipe = new Pipe(new RTCPeerConnection(await request(signal, 'ice')), signal)
    negotiating++
    try {
      await pipe.pc.setRemoteDescription({ type: 'offer', sdp: offer })
      const answer = await pipe.local()
      void welcome(pipe)
        .catch(() => {})
        .finally(() => {
          negotiating--
          pipe.close()
        })
      return answer
    } catch (e) {
      negotiating--
      pipe.close()
      throw e
    }
  }
}
