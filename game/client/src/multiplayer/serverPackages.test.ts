import { createHash } from 'node:crypto'
import { expect, test, vi } from 'vitest'
import { serverCatalog, verifyPackage } from './serverPackages'

function packageData(script = false) {
  const data = {
    manifest: JSON.stringify({
      format: 1,
      id: 'cove',
      type: 'mod',
      name: '礁石',
      version: '1.0.0',
      ...(script && { script: { entry: 'scripts/main.wasm' } }),
    }),
    files: { 'data/blocks/salt.json': '{}', 'data/worldgen.json': '{}' },
  }
  return { ...data, digest: createHash('sha256').update(JSON.stringify(data)).digest('hex') }
}

test('only matching data packages can participate in a session catalog', async () => {
  const pack = packageData()
  const reverse = { ...pack, files: Object.fromEntries(Object.entries(pack.files).reverse()) }
  expect(await verifyPackage(reverse, pack.digest)).toBe(reverse)
  await expect(verifyPackage({ ...pack, files: {} }, pack.digest)).rejects.toThrow('cv:serverPacks')
  const executable = packageData(true)
  await expect(verifyPackage(executable, executable.digest)).rejects.toThrow('cv:serverPacks')
})

test('bounded session handshake refuses oversized plans, duplicates and non-public packages', async () => {
  const digest = packageData().digest
  const request = vi.fn()
  for (const digests of [[digest], [digest, digest], ['../data']]) {
    const plan = new TextEncoder().encode(
      JSON.stringify({
        root: 'cove',
        roots: { cove: '*' },
        digests,
        available: digests.map(() => false),
      }),
    )
    const read = vi
      .fn()
      .mockResolvedValueOnce(Uint8Array.of(0, 0, 0, plan.length))
      .mockResolvedValueOnce(plan)
    await expect(serverCatalog(read, request, new AbortController().signal)).rejects.toThrow(
      'cv:serverPacks',
    )
  }
  const read = vi.fn().mockResolvedValueOnce(Uint8Array.of(0, 1, 0, 1))
  await expect(serverCatalog(read, request, new AbortController().signal)).rejects.toThrow(
    'cv:serverPacks',
  )
  expect(read).toHaveBeenCalledOnce()
  expect(request).not.toHaveBeenCalled()
})
