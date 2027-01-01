import { mkdtempDisposableSync } from 'node:fs'
import { tmpdir } from 'node:os'
import { chromium, test, expect } from '@playwright/test'
import { openPause, start, selectWorld } from './play-helpers.js'

test('measure live cvworld streaming with 512 dense journal regions', async ({ baseURL }) => {
  test.skip(!process.env.CV_LARGE_WORLD, 'Opt-in OPFS benchmark')
  test.setTimeout(180000)
  // Use a disposable disk profile. Incognito OPFS may not fit both the
  // generated journal and the second copy used as a streaming destination.
  const profile = mkdtempDisposableSync(tmpdir() + '/cv-large-')
  try {
    const context = await chromium.launchPersistentContext(profile.path, {
      baseURL,
      locale: 'zh-CN',
      args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'],
    })
    try {
      const page = context.pages()[0]
      await start(page)
      await openPause(page)
      await page.getByRole('button', { name: '保存并返回主菜单' }).click()
      await selectWorld(page)
      await expect(page.locator('li')).toHaveCount(1)
      const bytes = await page.evaluate(async () => {
        const dir = await navigator.storage.getDirectory()
        const write = async (name, text) => {
          const stream = await (await dir.getFileHandle(name, { create: true })).createWritable()
          await stream.write(text)
          await stream.close()
        }
        const name = (await Array.fromAsync(dir.keys())).find((n) => n.endsWith('.json'))
        const data = JSON.parse(await (await (await dir.getFileHandle(name)).getFile()).text())
        let bytes = 0
        for (let i = 1; i <= 512; i++) {
          const edits = []
          for (let x = i * 16; x < (i + 1) * 16; x++)
            for (let y = 0; y < 128; y++) for (let z = 0; z < 16; z++) edits.push([[x, y, z], null])
          const key = 'surface/' + i + '/0'
          const text = JSON.stringify(edits)
          const hash = await crypto.subtle.digest(
            'SHA-256',
            new TextEncoder().encode(JSON.stringify([data.id, key, text])),
          )
          const id = Array.from(new Uint8Array(hash), (v) => v.toString(16).padStart(2, '0')).join(
            '',
          )
          await write('craftverse-' + data.id + '-' + id + '.dat', text)
          data.save.records[key] = id
          bytes += text.length
        }
        await write(name, JSON.stringify(data))
        globalThis.showSaveFilePicker = () => dir.getFileHandle('sample.cvworld', { create: true })
        return bytes
      })
      await page.getByRole('button', { name: '编辑世界', exact: true }).click()
      const exportButton = page.getByRole('button', { name: '导出世界' })
      await expect(exportButton).toBeEnabled()
      const client = await page.context().newCDPSession(page)
      await client.send('HeapProfiler.collectGarbage')
      const usage = () => client.send('Runtime.getHeapUsage')
      const baseline = await usage()
      const peak = { ...baseline }
      let samples = 0
      await exportButton.click()
      while (await page.getByRole('progressbar').count()) {
        const sample = await usage()
        for (const key of Object.keys(sample)) peak[key] = Math.max(peak[key], sample[key])
        samples++
        await new Promise((resolve) => setTimeout(resolve, 25))
      }
      await expect(page.getByRole('alert')).toHaveCount(0)
      const size = await page.evaluate(async () => {
        const dir = await navigator.storage.getDirectory()
        return (await (await dir.getFileHandle('sample.cvworld')).getFile()).size
      })
      console.log(JSON.stringify({ bytes, size, baseline, peak, samples }))
      expect(size).toBeGreaterThan(bytes)
      expect(samples).toBeGreaterThan(0)
    } finally {
      await context.close()
    }
  } finally {
    profile.remove()
  }
})
