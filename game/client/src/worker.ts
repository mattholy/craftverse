let sequence = 0
export function ping(): Promise<number> {
  const id = ++sequence
  return new Promise((resolve, reject) => {
    const worker = new Worker(new URL('./echo.worker.ts', import.meta.url), { type: 'module' })
    const stop = () => {
      worker.terminate()
      clearTimeout(timer)
      window.removeEventListener('pagehide', stop)
    }
    const fail = () => {
      stop()
      reject(new Error('Worker #' + id + ' failed'))
    }
    const timer = setTimeout(fail, 3000)
    window.addEventListener('pagehide', stop)
    worker.onerror = fail
    worker.onmessage = ({ data }) => {
      if (data !== id) return fail()
      stop()
      resolve(id)
    }
    worker.postMessage(id)
  })
}
