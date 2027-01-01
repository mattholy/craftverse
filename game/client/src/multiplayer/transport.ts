const encode = new TextEncoder()
const decode = new TextDecoder('utf-8', { fatal: true })

// Development hosts are intentionally unavailable to embedded and published clients.
export function localClient() {
  return window.top === window && ['localhost', '127.0.0.1'].includes(location.hostname)
}

export function destination(address: string) {
  const parts = /^(https:\/\/127\.0\.0\.1:([1-9]\d{0,4})\/play)#([a-f0-9]{64})$/.exec(address)
  if (!parts || Number(parts[2]) > 65535) throw new Error('cv:serverAddress')
  const value = Uint8Array.from(parts[3]!.match(/../g)!, (hex) => parseInt(hex, 16))
  return { url: parts[1]!, value }
}

export async function connect(address: string, signal: AbortSignal) {
  const { url, value } = destination(address)
  if (
    !localClient() ||
    typeof WebTransport !== 'function' ||
    !('datagrams' in WebTransport.prototype)
  )
    throw new Error('cv:transport')
  const { catalog } = await import('./catalog')
  const manifest = await catalog(signal)
  signal.throwIfAborted()
  const session = new WebTransport(url, {
    serverCertificateHashes: [{ algorithm: 'sha-256', value }],
    requireUnreliable: true,
  })
  void session.closed.catch(() => {})
  const close = () => session.close()
  signal.addEventListener('abort', close, { once: true })
  const timer = setTimeout(close, 10000)
  try {
    await session.ready
    if (!session.datagrams || session.datagrams.maxDatagramSize < 4) throw new Error('cv:transport')
    const stream = await session.createBidirectionalStream()
    const writer = stream.writable.getWriter()
    const reader = stream.readable.getReader()
    const outgoing = session.datagrams.writable.getWriter()
    const incoming = session.datagrams.readable.getReader()
    await writer.write(encode.encode('CVWT'))
    const readCode = async () => {
      let reply = ''
      while (reply.length < 4) {
        const chunk = await reader.read()
        if (chunk.done) throw new Error('cv:transport')
        reply += decode.decode(chunk.value)
      }
      return reply
    }
    if ((await readCode()) !== 'CVOK') throw new Error('cv:transport')
    await outgoing.write(encode.encode('PING'))
    const packet = await incoming.read()
    if (packet.done || decode.decode(packet.value) !== 'PONG') throw new Error('cv:transport')
    await writer.write(manifest)
    const response = await readCode()
    await writer.write(encode.encode('DONE'))
    await writer.close()
    if (response === 'VERS') throw new Error('cv:serverVersion')
    if (response === 'PACK') throw new Error('cv:serverPacks')
    if (response === 'MAPS') throw new Error('cv:serverMapping')
    if (response !== 'PASS') throw new Error('cv:transport')
  } finally {
    clearTimeout(timer)
    signal.removeEventListener('abort', close)
    close()
  }
}
