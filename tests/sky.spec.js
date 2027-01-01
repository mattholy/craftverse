import { readFileSync } from 'node:fs'
import { test, expect } from '@playwright/test'
test.use({ launchOptions: { args: ['--enable-unsafe-webgpu', '--use-angle=swiftshader'] } })

test('sun and moon stay in world space through yaw, pitch and aspect changes', async ({ page }) => {
  await page.goto('./')
  const code = ['day', 'atmosphere']
    .map((name) => readFileSync(`game/engine/renderer/src/${name}.wgsl`, 'utf8'))
    .join('\n')
  const frames = await page.evaluate(async (code) => {
    const { GPUBufferUsage: B, GPUTextureUsage: T, GPUMapMode: M } = globalThis
    const device = await (await navigator.gpu.requestAdapter()).requestDevice()
    const module = device.createShaderModule({ code })
    const pipeline = await device.createRenderPipelineAsync({
      layout: 'auto',
      vertex: { module, entryPoint: 'vertex' },
      fragment: { module, entryPoint: 'fragment', targets: [{ format: 'rgba8unorm' }] },
    })
    const camera = device.createBuffer({ size: 48, usage: B.UNIFORM | B.COPY_DST })
    const atlas = device.createTexture({
      size: [32, 288],
      format: 'rgba8unorm',
      usage: T.TEXTURE_BINDING | T.COPY_DST,
    })
    const group = (i, resource) =>
      device.createBindGroup({
        layout: pipeline.getBindGroupLayout(i),
        entries: [{ binding: 0, resource }],
      })
    const view = group(0, { buffer: camera }),
      tiles = group(1, atlas.createView())
    const frame = async (phase, yaw, pitch, width, mark) => {
      // A synthetic white patch in exactly one atlas row. Compare with the
      // same sky and a transparent patch, so the glow alone cannot pass.
      const pixels = new Uint8Array(4096)
      device.queue.writeTexture(
        { texture: atlas },
        new Uint8Array(4096 * 9),
        { bytesPerRow: 128 },
        [32, 288],
      )
      if (mark) pixels.fill(255)
      device.queue.writeTexture(
        { texture: atlas, origin: [0, phase === 0 ? 0 : 32, 0] },
        pixels,
        { bytesPerRow: 128 },
        [32, 32],
      )
      const out = device.createTexture({
        size: [width, 128],
        format: 'rgba8unorm',
        usage: T.RENDER_ATTACHMENT | T.COPY_SRC,
      })
      const result = device.createBuffer({ size: width * 128 * 4, usage: B.COPY_DST | B.MAP_READ })
      device.queue.writeBuffer(
        camera,
        0,
        new Float32Array([
          0.55,
          0,
          phase,
          0,
          Math.cos(yaw),
          Math.sin(yaw),
          Math.cos(pitch),
          Math.sin(pitch),
          width / 128,
          0,
          0,
          0,
        ]),
      )
      const encoder = device.createCommandEncoder()
      const pass = encoder.beginRenderPass({
        colorAttachments: [{ view: out.createView(), loadOp: 'clear', storeOp: 'store' }],
      })
      pass.setPipeline(pipeline)
      pass.setBindGroup(0, view)
      pass.setBindGroup(1, tiles)
      pass.draw(3)
      pass.end()
      encoder.copyTextureToBuffer({ texture: out }, { buffer: result, bytesPerRow: width * 4 }, [
        width,
        128,
      ])
      device.queue.submit([encoder.finish()])
      await result.mapAsync(M.READ)
      const data = new Uint8Array(result.getMappedRange()).slice()
      result.destroy()
      out.destroy()
      return data
    }
    const centers = []
    for (const phase of [0, 0.5]) {
      for (const [yaw, pitch, width] of [
        [0, 0, 128],
        [0.27, 0.18, 256],
        [Math.PI, 0, 128],
      ]) {
        const a = await frame(phase, yaw, pitch, width, false)
        const b = await frame(phase, yaw, pitch, width, true)
        let x = 0,
          y = 0,
          n = 0
        for (let i = 0; i < a.length / 4; i++) {
          if (b[4 * i + 2] > a[4 * i + 2] + 8) {
            x += (i % width) - width / 2 + 0.5
            y += Math.floor(i / width) - 64 + 0.5
            n++
          }
        }
        centers.push(n ? [x / n, y / n] : null)
      }
    }
    device.destroy()
    return centers
  }, code)
  for (const i of [0, 3]) {
    expect(Math.abs(frames[i][0])).toBeLessThan(2)
    expect(Math.abs(frames[i][1])).toBeLessThan(2)
    expect(frames[i + 1][0]).toBeLessThan(-20)
    expect(frames[i + 1][1]).toBeGreaterThan(12)
    expect(frames[i + 2]).toBeNull()
  }
})
