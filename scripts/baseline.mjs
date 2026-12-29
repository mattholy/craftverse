import { accessSync } from 'node:fs'

for (const entry of [
  'README.md',
  'docs/README.md',
  'game/README.md',
  'game/engine/README.md',
  'server/README.md',
  'mod_sdk/README.md',
  'mod_sdk/examples/wind-brick/manifest.json',
  'mod_sdk/examples/wind-brick/data/blocks/wind_brick.json',
]) {
  accessSync(entry)
  console.log(entry)
}
