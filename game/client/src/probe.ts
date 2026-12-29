import { ping } from './worker'
import { load } from './generated/engine.js'
export async function probe() {
  const build = await load()
  if (build !== __BUILD__) throw new Error('Engine build mismatch: ' + build + ' / ' + __BUILD__)
  return (
    build +
    (typeof Worker === 'undefined' ? ' · Worker unavailable' : ' · Worker #' + (await ping()))
  )
}
