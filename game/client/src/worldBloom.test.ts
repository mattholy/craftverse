import { expect, test, vi } from 'vitest'
import { worldBloom } from './worldBloom'

function setup() {
  const canvas = { width: 800, height: 600, dataset: {} as DOMStringMap }
  const redraw = vi.fn()
  const scene = {
    clear_effect: vi.fn(),
    set_effect: vi.fn(),
    prepare_effect: vi.fn(async () => ({ free: vi.fn() })),
  }
  const bloom = worldBloom(redraw)
  const frame = () => bloom.afterDraw(scene, canvas)
  return { canvas, scene, frame, redraw, bloom }
}

test('a disabled shader allocates nothing and settings change the built-in strength', async () => {
  const { canvas, frame, scene, bloom, redraw } = setup()
  frame()
  expect(scene.prepare_effect).not.toHaveBeenCalled()
  expect(canvas.dataset.bloom).toBe('0')
  for (const strength of [0.5, 0.1]) {
    bloom.configure(strength)
    frame()
    frame()
    await Promise.resolve()
    expect(scene.prepare_effect).toHaveBeenLastCalledWith(JSON.stringify({ bloom: strength }))
    expect(canvas.dataset.bloom).toBe(String(strength))
  }
  expect(scene.set_effect).toHaveBeenCalledTimes(2)
  expect(redraw).toHaveBeenCalledTimes(2)
  bloom.configure(0)
  frame()
  expect(scene.clear_effect).toHaveBeenCalledTimes(2)
  expect(canvas.dataset.bloom).toBe('0')
})

test('stale effects are freed after a resize or world exit', async () => {
  const { canvas, frame, scene, bloom } = setup()
  const first = { free: vi.fn() }
  const second = { free: vi.fn() }
  scene.prepare_effect.mockResolvedValueOnce(first).mockResolvedValueOnce(second)
  bloom.configure(1)
  frame()
  canvas.width++
  frame()
  bloom.configure(0)
  await Promise.resolve()
  expect(first.free).toHaveBeenCalledOnce()
  expect(second.free).toHaveBeenCalledOnce()
  expect(scene.set_effect).not.toHaveBeenCalled()
})

test('failed allocations fall back without retrying every frame', async () => {
  const { canvas, frame, scene, bloom } = setup()
  scene.prepare_effect.mockImplementationOnce(() => {
    throw new Error('cv:budget')
  })
  bloom.configure(1)
  frame()
  frame()
  expect(scene.prepare_effect).toHaveBeenCalledOnce()
  expect(bloom.problem.value?.key).toBe('lighting.fallback')
  expect(canvas.dataset.bloom).toBe('0')
  canvas.width--
  frame()
  await Promise.resolve()
  expect(bloom.problem.value).toBeUndefined()
  expect(canvas.dataset.bloom).toBe('1')
})
