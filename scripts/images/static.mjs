import { createServer } from 'node:http'
import { readFile } from 'node:fs/promises'
import { extname } from 'node:path'
const mime = {
  '.html': 'text/html',
  '.js': 'text/javascript',
  '.css': 'text/css',
  '.wasm': 'application/wasm',
  '.svg': 'image/svg+xml',
  '.png': 'image/png',
  '.json': 'application/json',
}
createServer(async (req, res) => {
  const path = new URL(req.url, 'http://localhost').pathname
  const file = path === '/' ? '/index.html' : path
  try {
    if (!/^\/(assets\/)?[\w.-]+$/.test(file) || !mime[extname(file)]) throw new Error()
    const data = await readFile('/site' + file)
    res
      .writeHead(200, {
        'Content-Type': mime[extname(file)],
        'Cache-Control': file.startsWith('/assets/')
          ? 'public, max-age=31536000, immutable'
          : 'no-cache',
      })
      .end(data)
  } catch {
    res.writeHead(404).end()
  }
}).listen(8080)
