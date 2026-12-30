import { commit, type Batch } from './storage'

self.onmessage = async ({ data }: MessageEvent<Batch>) => {
  try {
    self.postMessage(await commit(data))
  } catch {
    self.postMessage('cv:worldWrite')
  }
}
