// ZIP32 fixture writer. Test the real local and GitHub readers with identical
// archive bytes, without an external archiver or platform-specific metadata.
import { crc32, deflateRawSync } from 'node:zlib'

export function cvpack(files, stored = false) {
  const local = []
  const directory = []
  let offset = 0
  for (const [path, text] of Object.entries(files)) {
    const name = Buffer.from(path)
    const data = Buffer.from(text)
    const body = stored ? data : deflateRawSync(data)
    const header = Buffer.alloc(30)
    header.writeUInt32LE(0x04034b50)
    header.writeUInt16LE(20, 4)
    header.writeUInt16LE(stored ? 0 : 8, 8)
    header.writeUInt32LE(crc32(data), 14)
    header.writeUInt32LE(body.length, 18)
    header.writeUInt32LE(data.length, 22)
    header.writeUInt16LE(name.length, 26)
    local.push(header, name, body)
    const index = Buffer.alloc(46)
    index.writeUInt32LE(0x02014b50)
    index.writeUInt16LE(20, 4)
    header.copy(index, 6, 4)
    index.writeUInt32LE(offset, 42)
    directory.push(index, name)
    offset += header.length + name.length + body.length
  }
  const end = Buffer.alloc(22)
  const entries = directory.length / 2
  const index = Buffer.concat(directory)
  end.writeUInt32LE(0x06054b50)
  end.writeUInt16LE(entries, 8)
  end.writeUInt16LE(entries, 10)
  end.writeUInt32LE(index.length, 12)
  end.writeUInt32LE(offset, 16)
  return Buffer.concat([...local, index, end])
}
