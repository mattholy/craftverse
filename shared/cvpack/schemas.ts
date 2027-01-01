import { readFileSync } from 'node:fs'
import { resolve } from 'node:path'
import Ajv from 'ajv/dist/2020.js'
import standaloneCode from 'ajv/dist/standalone/index.js'
// Only bundled schemas are compiled, on the build host. The browser
// receives plain validators without a compiler or dynamic code generation.
export const schemas = {
  name: 'craftverse-ui-schema',
  resolveId(id: string) {
    if (/^virtual:cv-(ui|theme|manifest|manifest\.cv)-schema$/.test(id)) return '\0' + id
  },
  load(this: { addWatchFile: (path: string) => void }, id: string) {
    const type = /^\0virtual:cv-(ui|theme|manifest|manifest\.cv)-schema$/.exec(id)?.[1]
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
}
