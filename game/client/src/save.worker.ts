import { spaceError } from './quota'
import { commit, type Batch } from './storage'

self.onmessage = async ({ data }: MessageEvent<Batch>) => {
  try {
    self.postMessage(await commit(data))
  } catch (e) {
    self.postMessage(spaceError(e) ? 'cv:quota' : 'cv:worldWrite')
  }
}
