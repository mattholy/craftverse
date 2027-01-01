import { localClient } from './transport'
interface Result {
  iceServers?: { urls: string; username?: string; credential?: string }[]
  iceTransportPolicy?: 'relay' | 'all'
  error?: string
  owner: string
  code: string
  ticket: string
  offers: { ticket: string; offer: string }[]
  answer?: string
}
export async function request(
  signal: AbortSignal,
  op: string,
  values: Record<string, string> = {},
): Promise<Result> {
  if (!localClient()) throw new Error('cv:roomPath')
  const response = await fetch('/__cv_room', {
    method: 'POST',
    signal: AbortSignal.any([signal, AbortSignal.timeout(6000)]),
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify({ ...values, op }),
    keepalive: op === 'close',
    redirect: 'error',
  })
  if (!response.ok) throw new Error('cv:roomPath')
  const result: Result = await response.json()
  if (result.error) throw new Error(result.error === 'full' ? 'cv:roomFull' : 'cv:roomExpired')
  if (
    op === 'ice' &&
    result.iceTransportPolicy === 'relay' &&
    !result.iceServers?.some(({ urls }) => /^turns?:[^/]/i.test(urls))
  )
    throw new Error('cv:roomPath')
  return result
}
export const delay = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms))
export async function invite(
  signal: AbortSignal,
  publish: (code: string) => void,
  accept: (offer: string) => Promise<string>,
) {
  const { code, owner } = await request(signal, 'open')
  function revoke() {
    publish('')
    void request(new AbortController().signal, 'close', { code, owner }).catch(() => {})
  }
  if (signal.aborted) return revoke()
  signal.addEventListener('abort', revoke, { once: true })
  publish(code)
  const seen = new Set<string>()
  try {
    while (!signal.aborted) {
      const { offers } = await request(signal, 'poll', { code, owner })
      for (const { offer, ticket } of offers) {
        if (seen.has(ticket)) continue
        seen.add(ticket)
        void accept(offer)
          .then((answer) => request(signal, 'answer', { code, owner, ticket, answer }))
          .catch(() => {})
      }
      await delay(500)
    }
  } finally {
    signal.removeEventListener('abort', revoke)
    revoke()
  }
}
