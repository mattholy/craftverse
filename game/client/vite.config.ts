import { signaling } from './signaling.ts'
import { createHash } from 'node:crypto'
import { writeFileSync, readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import Ajv from 'ajv/dist/2020.js'
import standaloneCode from 'ajv/dist/standalone/index.js'
import { defaultPackInfo, defaultTiles } from './default-tiles.ts'
import vue from '@vitejs/plugin-vue'
import { library } from './library.ts'
import { defineConfig } from 'vite'

const base = process.env.CV_BASE ?? '/'
const version = process.env.CV_VERSION ?? 'local-dev'
const sha = process.env.GITHUB_SHA ?? 'unknown'
const digest = (bytes: Buffer | string) => createHash('sha256').update(bytes).digest('hex')

const games = library(resolve(import.meta.dirname, '../..'), process.env.CV_GAME_CONFIG)
const packs = new Map(
  Object.values(games).flatMap((game) => game.packages.map((pack) => [pack.digest, pack] as const)),
)
const profiles = Object.fromEntries(
  Object.entries(games).map(([name, game]) => [
    name,
    { ...game, packages: game.packages.map((p) => p.digest) },
  ]),
)
export default defineConfig({
  base,
  plugins: [
    vue(),
    { name: 'cv-rooms', configureServer: signaling, configurePreviewServer: signaling },
    defaultTiles(),
    {
      name: 'cv-games',
      resolveId(id) {
        if (id === 'virtual:cv-games' || id.startsWith('virtual:cv-pack-')) return '\0' + id
      },
      load(id) {
        if (id === '\0virtual:cv-games') {
          const loaders = Array.from(
            packs.keys(),
            (digest) => `"${digest}":()=>import("virtual:cv-pack-${digest}").then(m=>m.default)`,
          )
          return `export const profiles=${JSON.stringify(profiles)}; export const loaders={${loaders.join(',')}}`
        }
        const digest = /^\0virtual:cv-pack-([a-f0-9]{64})$/.exec(id)?.[1]
        if (digest && packs.has(digest))
          return 'export default ' + JSON.stringify(packs.get(digest))
      },
    },
    // Only bundled schemas are compiled, on the build host. The browser
    // receives plain validators without a compiler or dynamic code generation.
    {
      name: 'craftverse-ui-schema',
      resolveId(id) {
        if (/^virtual:cv-(ui|theme|manifest)-schema$/.test(id)) return '\0' + id
      },
      load(id) {
        const type = /^\0virtual:cv-(ui|theme|manifest)-schema$/.exec(id)?.[1]
        if (!type) return
        const file = resolve(import.meta.dirname, `../../mod_sdk/schemas/${type}.schema.json`)
        this.addWatchFile(file)
        const ajv = new Ajv({ code: { source: true, esm: true }, ownProperties: true })
        const module = standaloneCode(ajv, ajv.compile(JSON.parse(readFileSync(file, 'utf8'))))
        // Ajv emits CommonJS runtime helpers even in standalone ESM mode.
        // Vite serves these virtual modules directly in development.
        return module.replace(
          /const (\w+) = require\("(ajv\/dist\/runtime\/\w+)"\)\.default;/g,
          'import $1Module from "$2.js";const $1 = $1Module.default ?? $1Module;',
        )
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
  server: {
    fs: {
      deny: [
        '.env',
        '.env.*',
        '*.{crt,pem}',
        '**/.git/**',
        '**/.cv-admin/**',
        '**/{admin.asc,admin.pub.asc,auth.json,members.json,audit.json}',
        '**/resources/.mc/**',
        '**/resources/default/assets/**',
      ],
    },
  },
  build: { assetsInlineLimit: 0 },
  define: {
    __SHA__: JSON.stringify(sha),
    __DIRTY__: process.env.CV_DIRTY === 'true',
    __DEFAULT_PACK__: JSON.stringify(defaultPackInfo()),
    __BUILD__: JSON.stringify(version),
    __RENDER_PROBE__: process.env.CV_RENDER_PROBE === '1',
  },
})
