import { defineConfig } from '@playwright/test'
const base = process.env.CV_BASE ?? '/'
const baseURL = 'http://127.0.0.1:4186' + base
export default defineConfig({
  testDir: 'tests',
  use: { locale: 'zh-CN', baseURL, screenshot: 'only-on-failure', trace: 'retain-on-failure' },
  webServer: { command: 'pnpm preview --host 127.0.0.1 --port 4186 --strictPort', url: baseURL },
})
