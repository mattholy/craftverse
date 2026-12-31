import { createHash } from 'node:crypto'
import { writeFileSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import Ajv from 'ajv/dist/2020.js'
import standaloneCode from 'ajv/dist/standalone/index.js'
import vue from '@vitejs/plugin-vue'
import { library } from './library.ts'
import { defineConfig } from 'vite'

const base = process.env.CV_BASE ?? '/'
const version = process.env.CV_VERSION ?? 'local-dev'
const sha = process.env.GITHUB_SHA ?? 'unknown'
const digest = (bytes: Buffer | string) => createHash('sha256').update(bytes).digest('hex')

export default defineConfig({
  base,
  plugins: [
    vue(),
    // Only bundled schemas are compiled, on the build host. The browser
    // receives plain validators without a compiler or dynamic code generation.
    {
      name: 'craftverse-ui-schema',
      resolveId(id) {
        if (id === 'virtual:cv-ui-schema' || id === 'virtual:cv-theme-schema') return '\0' + id
      },
      load(id) {
        const type = /^\0virtual:cv-(ui|theme)-schema$/.exec(id)?.[1]
        if (!type) return
        const file = resolve(import.meta.dirname, `../../mod_sdk/schemas/${type}.schema.json`)
        this.addWatchFile(file)
        const ajv = new Ajv({ code: { source: true, esm: true }, ownProperties: true })
        return standaloneCode(ajv, ajv.compile(JSON.parse(readFileSync(file, 'utf8'))))
      },
    },
    {
      name: 'craftverse-offline',
      apply: 'build',
      writeBundle(options, bundle) {
        if (!options.dir || !/^\/(?:[\w.-]+\/)*$/.test(base) || base.includes('..'))
          throw new Error('Invalid site root')
        const dir = options.dir
        const paths = [...new Set([...Object.keys(bundle), 'index.html', 'icon.svg'])].sort()
        const files = Object.fromEntries(
          paths.map((name) => [name, digest(readFileSync(resolve(dir, name)))]),
        )
        const worker = readFileSync(resolve(import.meta.dirname, 'service-worker.js'), 'utf8')
        const release = { version, sha, base, files, worker: digest(worker) }
        const data = JSON.stringify({ ...release, id: digest(JSON.stringify(release)) })
        writeFileSync(resolve(dir, 'offline.json'), data)
        writeFileSync(
          resolve(dir, 'sw.js'),
          'globalThis.craftverseRelease=' + data + ';\n' + worker,
        )
      },
    },
  ],
  build: { assetsInlineLimit: 0 },
  define: {
    __GAMES__: JSON.stringify(
      library(resolve(import.meta.dirname, '../..'), process.env.CV_GAME_CONFIG),
    ),
    __SHA__: JSON.stringify(sha),
    __DIRTY__: process.env.CV_DIRTY === 'true',
    __BUILD__: JSON.stringify(version),
  },
})
