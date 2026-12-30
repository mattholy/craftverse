import { generator, type Job } from './generate'
let run: ReturnType<typeof generator>
self.onmessage = ({ data }: MessageEvent<WebAssembly.Module | Job>) => {
  if (data instanceof WebAssembly.Module) {
    run = generator(data)
    return
  }
  try {
    const result = run(data)
    self.postMessage(result, { transfer: [result.buffer] })
  } catch (error) {
    self.postMessage(error instanceof Error ? error.message : String(error))
  }
}
