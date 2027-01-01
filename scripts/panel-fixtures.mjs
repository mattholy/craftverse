import { cvpack } from './cvpack-fixture.mjs'

// Use the same files for the authenticated panel API (base64 icon) and
// player-side archive tests (PNG bytes), without relying on SDK examples.
export function filesFor(id, meta, files) {
  const image = 'assets/' + id + '/icon.png'
  return {
    'manifest.cv.json': JSON.stringify({
      format: 1,
      id,
      name: id,
      version: [1, 0, 0],
      icon: image,
      author: 'Estuary',
      short_desc: 'Public test pack',
      long_desc: 'README.md',
      ...meta,
    }),
    [image]:
      'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=',
    'README.md': '# Tide pool\n**Harbor** workshop',
    ...files,
  }
}

export function packBytes(files, stored = false) {
  return cvpack(
    Object.fromEntries(
      Object.entries(files).map(([key, text]) => [
        key,
        key.endsWith('.png') ? Buffer.from(text, 'base64') : text,
      ]),
    ),
    stored,
  )
}

export function release(files, version) {
  const manifest = JSON.parse(files['manifest.cv.json'])
  const result = {
    ...files,
    'manifest.cv.json': JSON.stringify({ ...manifest, version }),
  }
  const palette = 'resources/resource.json'
  if (files[palette])
    result[palette] = JSON.stringify({ ...JSON.parse(files[palette]), version: version.join('.') })
  return result
}
