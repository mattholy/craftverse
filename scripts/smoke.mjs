import { execFileSync } from 'node:child_process'

for (const base of ['/', '/craftverse/']) {
  console.log('Testing ' + base)
  execFileSync(process.execPath, [process.env.npm_execpath, 'test:browser'], {
    env: { ...process.env, CV_BASE: base },
    stdio: 'inherit',
  })
}
