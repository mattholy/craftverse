// Only disturb motion. The real browser still transports all reliable control and chunk data.
export function weakNetwork() {
  let n = 0
  const wait = () => new Promise((resolve) => setTimeout(resolve, n % 2 ? 15 : 55))
  const proto = globalThis.ReadableStreamDefaultReader.prototype
  const read = proto.read
  proto.read = async function () {
    for (;;) {
      const item = await read.call(this)
      if (
        !globalThis.weak ||
        !(item.value instanceof Uint8Array) ||
        item.value.length > 1400 ||
        !new TextDecoder().decode(item.value).includes('"eye":')
      )
        return item
      n++
      if (n % 5 === 0) continue
      await wait()
      return item
    }
  }
  globalThis.lanes = {}
  const send = globalThis.RTCDataChannel.prototype.send
  globalThis.RTCDataChannel.prototype.send = function (data) {
    if (globalThis.stalled) return
    const stats = (globalThis.lanes[this.label] ??= {
      ordered: this.ordered,
      retries: this.maxRetransmits,
      count: 0,
    })
    stats.count++
    return send.call(this, data)
  }
  const peer = globalThis.RTCPeerConnection.prototype
  const create = peer.createDataChannel
  peer.createDataChannel = function (...args) {
    const c = create.apply(this, args)
    if (c.label === 'motion')
      c.addEventListener('message', (event) => {
        if (!globalThis.weak || !event.data.includes('"eye":')) return
        event.stopImmediatePropagation()
        n++
        if (n % 5 !== 0) void wait().then(() => c.onmessage?.(event))
      })
    return c
  }
}
