// Bounded ZIP32 reader shared by both browser entry points. Only data files
// are decoded, never extracted to a filesystem or used as module paths.
const maxBytes = 8 * 1024 * 1024
const invalid = () => new Error('packageInvalid')
const tooLarge = () => new Error('packageSize')
const utf8 = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })
const crcTable = Uint32Array.from({ length: 256 }, (_, i) => {
  let word = i
  for (let bit = 0; bit < 8; bit++) word = (word >>> 1) ^ (word & 1 ? 0xedb88320 : 0)
  return word
})
function crc32(bytes: Uint8Array) {
  let crc = -1
  for (const b of bytes) crc = crcTable[(crc ^ b) & 255]! ^ (crc >>> 8)
  return ~crc >>> 0
}
async function inflate(input: Uint8Array, size: number) {
  const reader = new Blob([new Uint8Array(input)])
    .stream()
    .pipeThrough(new DecompressionStream('deflate-raw'))
    .getReader()
  const output = new Uint8Array(size)
  let used = 0
  try {
    for (;;) {
      const { done, value } = await reader.read()
      if (done) break
      if (used + value.length > size) throw tooLarge()
      output.set(value, used)
      used += value.length
    }
    if (used !== size) throw invalid()
    return output
  } finally {
    await reader.cancel().catch(() => {})
  }
}
export async function unpack(bytes: Uint8Array): Promise<Record<string, string>> {
  if (bytes.length > maxBytes) throw tooLarge()
  const view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength)
  const u16 = (at: number) => view.getUint16(at, true)
  const u32 = (at: number) => view.getUint32(at, true)
  let end = bytes.length - 22
  const first = Math.max(0, end - 65535)
  while (end >= first && (u32(end) !== 0x06054b50 || end + 22 + u16(end + 20) !== bytes.length))
    end--
  if (end < first || u32(end + 4) !== 0 || u16(end + 8) !== u16(end + 10)) throw invalid()
  const count = u16(end + 10)
  if (count > 2048) throw tooLarge()
  const index = u32(end + 16)
  if (index + u32(end + 12) !== end) throw invalid()
  const entries = []
  const names = new Set<string>()
  let pos = index
  let total = 0
  for (let i = 0; i < count; i++) {
    if (pos + 46 > end || u32(pos) !== 0x02014b50) throw invalid()
    const flags = u16(pos + 8)
    const method = u16(pos + 10)
    const crc = u32(pos + 16)
    const length = u32(pos + 20)
    const size = u32(pos + 24)
    const n = u16(pos + 28)
    const kind = (u32(pos + 38) >>> 16) & 0xf000
    const start = u32(pos + 42)
    if (
      flags & ~0x080e ||
      ![0, 8].includes(method) ||
      u16(pos + 34) ||
      n > 256 ||
      pos + 46 + n > end
    )
      throw invalid()
    const path = utf8.decode(bytes.subarray(pos + 46, pos + 46 + n))
    const dir = path.endsWith('/')
    if (
      names.has(path.toLowerCase()) ||
      !/^(?:[a-zA-Z0-9_-]+\/)*(?:[a-zA-Z0-9_-]+(?:\.[a-zA-Z0-9_-]+)*\.(?:json|md|png)|LICENSE)?$/.test(
        path,
      ) ||
      !path ||
      (dir && size) ||
      (kind && kind !== (dir ? 0x4000 : 0x8000))
    )
      throw invalid()
    names.add(path.toLowerCase())
    if (
      start + 30 > index ||
      u32(start) !== 0x04034b50 ||
      u16(start + 6) !== flags ||
      u16(start + 8) !== method ||
      u16(start + 26) !== n
    )
      throw invalid()
    const data = start + 30 + n + u16(start + 28)
    let stop = data + length
    if (stop > index || utf8.decode(bytes.subarray(start + 30, start + 30 + n)) !== path)
      throw invalid()
    // Streaming ZIP writers may put sizes and CRC in a data descriptor.
    let info = start + 14
    if (flags & 8) {
      if (stop + 12 > index) throw invalid()
      info = stop + (u32(stop) === 0x08074b50 ? 4 : 0)
      stop = info + 12
    }
    if (
      stop > index ||
      u32(info) !== crc ||
      u32(info + 4) !== length ||
      u32(info + 8) !== size ||
      (method === 0 && length !== size)
    )
      throw invalid()
    total += size
    if (total > maxBytes) throw tooLarge()
    entries.push({ path, start, data, stop, size, length, method, crc, dir })
    pos += 46 + n + u16(pos + 30) + u16(pos + 32)
  }
  if (pos !== end || names.has('manifest.json') || !names.has('manifest.cv.json')) throw invalid()
  const files: Record<string, string> = {}
  let next = 0
  for (const entry of entries.sort((a, b) => a.start - b.start)) {
    if (entry.start !== next) throw invalid()
    next = entry.stop
    const input = bytes.subarray(entry.data, entry.data + entry.length)
    const raw = entry.method === 8 ? await inflate(input, entry.size) : input
    if (crc32(raw) !== entry.crc) throw invalid()
    if (!entry.dir) {
      if (entry.path.endsWith('.png')) {
        if (raw.length > 128 * 1024) throw tooLarge()
        let binary = ''
        for (let i = 0; i < raw.length; i += 8192)
          binary += String.fromCharCode(...raw.subarray(i, i + 8192))
        files[entry.path] = btoa(binary)
      } else files[entry.path] = utf8.decode(raw)
    }
  }
  if (next !== index || !Object.hasOwn(files, 'manifest.cv.json')) throw invalid()
  return files
}

// Export the already validated, small UI bundles as uncompressed ZIP entries.
// Preserve their manifest and directory structure for a later import.
export function archive(files: Record<string, string>): Uint8Array<ArrayBuffer> {
  const encode = new TextEncoder()
  const items = Object.entries(files).map(([name, text]) => ({
    name: encode.encode(name),
    body: name.endsWith('.png')
      ? Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
      : encode.encode(text),
  }))
  const length = items.reduce((n, item) => n + 76 + 2 * item.name.length + item.body.length, 22)
  if (length > maxBytes || items.length > 2048) throw tooLarge()
  const result = new Uint8Array(length)
  const view = new DataView(result.buffer)
  const u16 = (at: number, n: number) => view.setUint16(at, n, true)
  const u32 = (at: number, n: number) => view.setUint32(at, n, true)
  const index = items.reduce((n, item) => n + 30 + item.name.length + item.body.length, 0)
  let pos = 0
  let dir = index
  for (const { name, body } of items) {
    u32(pos, 0x04034b50)
    u16(pos + 4, 20)
    u16(pos + 12, 0x21)
    u32(pos + 14, crc32(body))
    u32(pos + 18, body.length)
    u32(pos + 22, body.length)
    u16(pos + 26, name.length)
    result.set(name, pos + 30)
    result.set(body, pos + 30 + name.length)
    u32(dir, 0x02014b50)
    u16(dir + 4, 20)
    result.copyWithin(dir + 6, pos + 4, pos + 30)
    u32(dir + 42, pos)
    result.set(name, dir + 46)
    pos += 30 + name.length + body.length
    dir += 46 + name.length
  }
  u32(dir, 0x06054b50)
  u16(dir + 8, items.length)
  u16(dir + 10, items.length)
  u32(dir + 12, dir - index)
  u32(dir + 16, index)
  return result
}

// Bound the decoded dimensions before the host hands the icon to an image
// decoder. Require a complete, single-frame PNG and check every chunk CRC.
export function png(text: string) {
  if (text.length > 174764) return false
  const raw = Uint8Array.from(atob(text), (c) => c.charCodeAt(0))
  if (
    raw.length < 57 ||
    raw.length > 131072 ||
    utf8.decode(raw.slice(1, 8)) !== 'PNG\r\n\x1a\n' ||
    raw[0] !== 137
  )
    return false
  const view = new DataView(raw.buffer)
  let data = false
  for (let p = 8; p + 12 <= raw.length; ) {
    const size = view.getUint32(p),
      end = p + 8 + size
    if (end + 4 > raw.length || view.getUint32(end) !== crc32(raw.subarray(p + 4, end)))
      return false
    const kind = utf8.decode(raw.subarray(p + 4, p + 8))
    if (p === 8) {
      if (
        kind !== 'IHDR' ||
        size !== 13 ||
        ![view.getUint32(16), view.getUint32(20)].every((n) => n >= 1 && n <= 512)
      )
        return false
    } else if (kind === 'IHDR' || kind === 'acTL') return false
    if (kind === 'IDAT' && size) data = true
    if (kind === 'IEND') return data && size === 0 && end + 4 === raw.length
    p = end + 4
  }
  return false
}
