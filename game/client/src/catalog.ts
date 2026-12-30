// Resolve writes only after commit. Close connections between operations so other
// tabs can upgrade the catalog without waiting for the menu to close.
export function catalog<T>(
  name: string,
  mode: 'readonly' | 'readwrite',
  run: (store: IDBObjectStore) => IDBRequest<T>,
) {
  return new Promise<T>((resolve, reject) => {
    const open = indexedDB.open('craftverse-' + name, 1)
    open.onupgradeneeded = () => open.result.createObjectStore('entries')
    open.onerror = () => reject(open.error)
    open.onsuccess = () => {
      const db = open.result
      try {
        const tx = db.transaction('entries', mode)
        tx.onabort = () => reject(tx.error)
        const request = run(tx.objectStore('entries'))
        tx.oncomplete = () => resolve(request.result)
      } catch (e) {
        reject(e)
      } finally {
        db.close()
      }
    }
  })
}
