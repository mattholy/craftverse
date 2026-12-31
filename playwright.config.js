import { defineConfig } from '@playwright/test'
const localPack = process.env.CV_TEST_LOCAL_PACK === '1'
const base = process.env.CV_BASE ?? '/'
const baseURL = 'http://127.0.0.1:4186' + base
export default defineConfig({
  testDir: 'tests',
  ...(localPack ? { testMatch: '**/local-pack.spec.js' } : { testIgnore: '**/local-pack.spec.js' }),
  use: {
    locale: 'zh-CN',
    baseURL,
    screenshot: localPack ? 'off' : 'only-on-failure',
    trace: localPack ? 'off' : 'retain-on-failure',
  },
  webServer: {
    env: { CV_LOCAL_PACK: localPack ? '1' : '0' },
    command: 'pnpm preview --host 127.0.0.1 --port 4186 --strictPort',
    url: baseURL,
  },
})
