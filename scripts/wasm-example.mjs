import { execFileSync } from 'node:child_process'
import { readFileSync } from 'node:fs'

export function wasmExample(pkg, example) {
  const args = ['--locked', '--release', '-p', pkg, '--example', example]
  const cargo = (...args) => execFileSync('cargo', args, { encoding: 'utf8' })
  const build = cargo(
    'build',
    ...args,
    '--target',
    'wasm32-unknown-unknown',
    '--message-format=json',
  )
  const artifact = build
    .trim()
    .split('\n')
    .map((line) => JSON.parse(line))
    .find((m) => m.target?.name === example && m.executable)
  return readFileSync(artifact.executable)
}
