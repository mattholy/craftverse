let sequence = 0
export function ping(signal: AbortSignal): Promise<number> {
  const id = ++sequence
  return new Promise((resolve, reject) => {
    signal.throwIfAborted()
    const worker = new Worker(new URL('./echo.worker.ts', import.meta.url), { type: 'module' })
    const stop = () => {
      worker.onmessage = worker.onerror = worker.onmessageerror = null
      worker.terminate()
      clearTimeout(timer)
      signal.removeEventListener('abort', cancel)
    }
    const cancel = () => {
      stop()
      reject(signal.reason)
    }
    const fail = () => {
      stop()
      reject(new Error('cv:worker:' + id))
    }
    const timer = setTimeout(fail, 3000)
    signal.addEventListener('abort', cancel)
    worker.onerror = worker.onmessageerror = fail
    worker.onmessage = ({ data }) => {
      if (data !== id) return fail()
      stop()
      resolve(id)
    }
    try {
      worker.postMessage(id)
    } catch {
      fail()
    }
  })
}
