import type { joinIdentity } from '../identity/vault'

export interface Presence {
  game: import('./replica').Replica
  takeover: boolean
  packages?: (required: import('./installedPacks').Requirement[]) => void
  waiting?: (state: 'idle' | 'switching' | 'sync') => void
  identity: Awaited<ReturnType<typeof joinIdentity>>
  update: (players: Record<string, string>, self: string, world: string, path?: string) => void
}

const encode = new TextEncoder()
const decode = new TextDecoder('utf-8', { fatal: true })

// Development hosts are intentionally unavailable to embedded and published clients.
export function localClient() {
  return (
    typeof window !== 'undefined' &&
    window.top === window &&
    window.isSecureContext === true &&
    ['http:', 'https:'].includes(location.protocol) &&
    ['localhost', '127.0.0.1'].includes(location.hostname)
  )
}

export function destination(address: string) {
  const parts = /^(https:\/\/127\.0\.0\.1:([1-9]\d{0,4})\/play)#([a-f0-9]{64})$/.exec(address)
  if (!parts || Number(parts[2]) > 65535) throw new Error('cv:serverAddress')
  const value = Uint8Array.from(parts[3]!.match(/../g)!, (hex) => parseInt(hex, 16))
  return { url: parts[1]!, value }
}

// Streams can split or coalesce frames at any byte boundary.
export function exact(reader: ReadableStreamDefaultReader<Uint8Array>) {
  let buffered: Uint8Array = new Uint8Array()
  return async (count: number) => {
    if (count < 1 || count > 16384) throw new Error('cv:transport')
    const result = new Uint8Array(count)
    let offset = 0
    while (offset < count) {
      if (!buffered.length) {
        const chunk = await reader.read()
        if (chunk.done) throw new Error('cv:transport')
        buffered = chunk.value
      }
      const size = Math.min(buffered.length, count - offset)
      result.set(buffered.subarray(0, size), offset)
      buffered = buffered.subarray(size)
      offset += size
    }
    return result
  }
}

export async function connect(address: string, signal: AbortSignal, presence?: Presence) {
  const { url, value } = destination(address)
  if (
    !localClient() ||
    typeof WebTransport !== 'function' ||
    !('datagrams' in WebTransport.prototype)
  )
    throw new Error('cv:transport')
  const { catalog, itemNames } = await import('./catalog')
  let { manifest } = await catalog(signal)
  signal.throwIfAborted()
  const session = new WebTransport(url, {
    serverCertificateHashes: [{ algorithm: 'sha-256', value }],
    requireUnreliable: true,
  })
  void session.closed.catch(() => {})
  const close = () => session.close()
  signal.addEventListener('abort', close, { once: true })
  let timer = setTimeout(close, 10000)
  try {
    await session.ready
    if (!session.datagrams || session.datagrams.maxDatagramSize < 4) throw new Error('cv:transport')
    const stream = await session.createBidirectionalStream()
    const writer = stream.writable.getWriter()
    const reader = stream.readable.getReader()
    const outgoing = session.datagrams.writable.getWriter()
    const incoming = session.datagrams.readable.getReader()
    await writer.write(encode.encode('CVWT'))
    const read = exact(reader)
    const readCode = async () => decode.decode(await read(4))
    if ((await readCode()) !== 'CVOK') throw new Error('cv:transport')
    await outgoing.write(encode.encode('PING'))
    const packet = await incoming.read()
    if (packet.done || decode.decode(packet.value) !== 'PONG') throw new Error('cv:transport')
    await writer.write(manifest)
    let response = await readCode()
    if (response === 'WAIT') {
      if (!presence) {
        await writer.write(encode.encode('DONE'))
        return 'idle' as const
      }
      clearTimeout(timer)
      presence.waiting?.('idle')
      await writer.write(encode.encode('HOLD'))
      response = await readCode()
      timer = setTimeout(close, 10000)
      presence.waiting?.('switching')
    }
    if (response !== 'PLAN') throw new Error('cv:serverVersion')
    const initial = await readCode()
    // The developer probe may explicitly check a profile. Real joins always
    // select the server's packages, including after a change of world.
    if (!presence && new URLSearchParams(location.search).has('profile')) {
      if (initial === 'PACK') throw new Error('cv:serverPacks')
      if (initial === 'MAPS') throw new Error('cv:serverMapping')
    }
    presence?.waiting?.('sync')
    const { serverCatalog } = await import('./serverPackages')
    const selected = await serverCatalog(read, signal)
    signal.throwIfAborted()
    if (selected.missing) {
      // Release the transport and its server slot before asking for consent.
      await writer.write(encode.encode('DONE'))
      return selected
    }
    manifest = selected.catalog
    await writer.write(encode.encode('SYNC'))
    await writer.write(manifest)
    await writer.write(selected.receipt)
    response = await readCode()
    if (!presence || response !== 'PASS') {
      await writer.write(encode.encode('DONE'))
      // The host may close immediately after DONE. Its verdict is already complete.
    }
    if (response === 'NEXT') return 'recheck' as const
    if (response === 'VERS') throw new Error('cv:serverVersion')
    if (response === 'PACK') throw new Error('cv:serverPacks')
    if (response === 'MAPS') throw new Error('cv:serverMapping')
    if (response !== 'PASS') throw new Error('cv:transport')
    if (!presence) return
    presence.game.name = itemNames(selected.selection)
    presence.packages?.(selected.required)
    await writer.write(encode.encode(presence.takeover ? 'TAKE' : 'JOIN'))
    await writer.write(presence.identity.hello)
    const accepted = await readCode()
    if (accepted === 'NEXT') return 'switch' as const
    if (accepted !== 'LIVE') throw new Error('cv:transport')
    const challenge = await read(48)
    const view = new DataView(challenge.buffer)
    const world = view.getBigUint64(0).toString()
    const self = view.getBigUint64(8).toString()
    await writer.write(await presence.identity.prove(manifest.subarray(0, 2), value, challenge))
    void (async () => {
      const streams = session.incomingUnidirectionalStreams.getReader()
      for (;;) {
        const stream = await streams.read()
        if (stream.done) break
        const chunks = stream.value.getReader()
        let data = ''
        for (;;) {
          const chunk = await chunks.read()
          if (chunk.done) break
          data += decode.decode(chunk.value)
          if (data.length > 262144) throw new Error('cv:transport')
        }
        presence.game.bulk(data)
      }
    })().catch(close)
    presence.game.send = (packet) => {
      const data = encode.encode(packet)
      if (data.length > 1024) return
      void writer.write(Uint8Array.of(data.length >> 8, data.length & 255, ...data)).catch(close)
    }
    presence.game.drive = (packet) => {
      if ((outgoing.desiredSize ?? 0) > 0) void outgoing.write(encode.encode(packet)).catch(close)
    }
    void (async () => {
      for (;;) {
        const packet = await incoming.read()
        if (packet.done) break
        presence.game.motion(decode.decode(packet.value))
      }
    })().catch(close)
    for (;;) {
      const length = new DataView((await read(2)).buffer).getUint16(0)
      if (!length) throw new Error('cv:joinDenied')
      if (length === 0xffff) throw new Error('cv:joinBanned')
      if (length === 0xfffe) return 'switch' as const
      if (length === 0xfffd) return 'recheck' as const
      const players = JSON.parse(decode.decode(await read(length)))
      if (players?.chat) {
        presence.game.chat.receive(players.chat)
        continue
      }
      if (players?.receipt) {
        presence.game.result(players.receipt, players.last)
        continue
      }
      if (
        !players ||
        typeof players !== 'object' ||
        Array.isArray(players) ||
        !Object.hasOwn(players, self) ||
        Object.keys(players).length > 16 ||
        Object.entries(players).some(
          ([id, name]) =>
            !/^[1-9]\d{0,19}$/.test(id) || typeof name !== 'string' || name.length > 32,
        )
      )
        throw new Error('cv:transport')
      signal.throwIfAborted()
      clearTimeout(timer)
      presence.update(players, self, world)
    }
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', close)
    close()
  }
}
