export function download(name: string, data: string | Uint8Array<ArrayBuffer>) {
  const link = document.createElement('a')
  link.download = name
  link.href = URL.createObjectURL(new Blob([data], { type: 'application/octet-stream' }))
  try {
    link.click()
  } finally {
    window.setTimeout(() => URL.revokeObjectURL(link.href), 1000)
  }
}
