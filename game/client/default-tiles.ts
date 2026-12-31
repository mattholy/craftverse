import { existsSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import type { Plugin, PreviewServer, ViteDevServer } from 'vite'

const dir = resolve(import.meta.dirname, '../content/resources')
const key = 'virtual:cv-default-tiles'

function image(path: string) {
  if (!existsSync(path)) return
  const png = readFileSync(path)
  if (png.length < 33 || png.length > 65536 || png.readUInt32BE(0) !== 0x89504e47) return
  const height = png.readUInt32BE(20)
  if (png.readUInt32BE(16) !== 16 || height < 16 || height > 1024 || height % 16) return
  return png.toString('base64')
}

export function readTiles(root: string, local: boolean) {
  const spec: Record<string, string | string[]> = JSON.parse(
    readFileSync(resolve(root, 'default.json'), 'utf8'),
  )
  const tiles: Record<string, string[]> = {}
  for (const [block, value] of Object.entries(spec)) {
    const namespace = /^([a-z0-9_-]+):[a-z0-9_/-]+$/.exec(block)?.[1]
    const faces = typeof value === 'string' ? [value, value, value] : value
    if (!namespace || !Array.isArray(faces) || faces.length !== 3) continue
    const images: string[] = []
    for (const face of faces) {
      const match = /^([a-z0-9_]+)(#[a-f0-9]{6})?$/.exec(face)
      if (!match) break
      const path = resolvePath(namespace, match[1]!)
      const owned = image(resolve(root, 'default', path))
      if (owned) {
        images.push(owned)
        continue
      }
      // TODO(CV-09): Only the loopback middleware may read the temporary pack.
      if (!local) break
      const temporary = image(resolve(root, 'mc', path))
      if (!temporary) break
      images.push(temporary + (match[2] ?? ''))
    }
    if (images.length === 3) tiles[block] = images
  }
  return tiles
}

function resolvePath(namespace: string, name: string) {
  return `assets/${namespace}/textures/block/${name}.png`
}

function serve(server: ViteDevServer | PreviewServer) {
  server.middlewares.use((req, res, next) => {
    if (
      req.method !== 'GET' ||
      req.url !== server.config.base + '__cv_local_tiles.json' ||
      !['::1', '127.0.0.1', '::ffff:127.0.0.1'].includes(req.socket.remoteAddress ?? '') ||
      !/^(localhost|127\.0\.0\.1|\[::1\])(:\d+)?$/.test(req.headers.host ?? '')
    )
      return next()
    res.setHeader('Content-Type', 'application/json')
    res.setHeader('Cache-Control', 'no-store')
    res.setHeader('Cross-Origin-Resource-Policy', 'same-origin')
    res.end(JSON.stringify(readTiles(dir, true)))
  })
}

export function defaultTiles(): Plugin {
  return {
    name: 'cv-default-tiles',
    configureServer: serve,
    configurePreviewServer: serve,
    resolveId(id) {
      if (id === key) return '\0' + id
    },
    load(id) {
      if (id !== '\0' + key) return
      return 'export default ' + JSON.stringify(readTiles(dir, false))
    },
  }
}
