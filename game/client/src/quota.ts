export async function capacity(bytes: number) {
  const estimate = await navigator.storage?.estimate?.().catch(() => undefined)
  if (
    estimate?.quota !== undefined &&
    estimate.usage !== undefined &&
    estimate.quota - estimate.usage < bytes
  )
    throw new DOMException('', 'QuotaExceededError')
}
export async function persist() {
  try {
    return (await navigator.storage.persisted()) || (await navigator.storage.persist())
  } catch {
    return false
  }
}
export function spaceError(e: unknown) {
  return e instanceof DOMException && e.name === 'QuotaExceededError'
}
