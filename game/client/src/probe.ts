import { ping } from './worker'
import { load } from './generated/engine.js'
import { msg } from './i18n'
export async function probe() {
  const build = await load()
  if (build !== __BUILD__) throw new Error('cv:build:' + build + ' / ' + __BUILD__)
  return typeof Worker === 'undefined'
    ? msg('app.noWorker', { build })
    : msg('app.probe', { build, id: await ping() })
}
