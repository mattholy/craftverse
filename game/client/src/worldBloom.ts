import { shallowRef } from 'vue'
import type { Scene } from './generated/gpu.js'
import { failure, msg, type Message } from './i18n'

type Renderer = Pick<Scene, 'prepare_effect' | 'set_effect' | 'clear_effect'>
type Target = Pick<HTMLCanvasElement, 'width' | 'height' | 'dataset'>
type Request = { scene: Renderer; width: number; height: number }

export function worldBloom(redraw: () => void) {
  const problem = shallowRef<Message>()
  let strength = 0
  let current: Request | undefined

  function configure(value: number) {
    if (strength === value) return false
    strength = value
    current?.scene.clear_effect()
    current = undefined
    problem.value = undefined
    return true
  }

  async function prepare(request: Request, canvas: Target) {
    const { scene } = request
    try {
      const candidate = await scene.prepare_effect(JSON.stringify({ bloom: strength }))
      // A resize, pack switch or world exit can invalidate an in-flight allocation.
      if (current !== request) return candidate.free()
      scene.set_effect(candidate)
      canvas.dataset.bloom = String(strength)
    } catch (error) {
      if (current !== request) return
      scene.clear_effect()
      problem.value = msg('lighting.fallback', { reason: failure(error) })
      return
    }
    redraw()
  }

  // first_person configures the target and drops its old effect on resize.
  // Retry failures only when a setting or the target changes.
  function afterDraw(scene: Renderer, canvas: Target) {
    if (!strength) {
      if (canvas.dataset.bloom !== '0') canvas.dataset.bloom = '0'
      return
    }
    const { width, height } = canvas
    if (current?.scene === scene && current.width === width && current.height === height) return
    current = { scene, width, height }
    canvas.dataset.bloom = '0'
    problem.value = undefined
    void prepare(current, canvas)
  }
  return { configure, afterDraw, problem }
}
