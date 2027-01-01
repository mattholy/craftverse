import { createHash } from 'node:crypto'
import { expect, test, vi } from 'vitest'
import { serverCatalog } from './serverPackages'
import { verifyPackage } from './installedPacks'
import { activateBloom, bloomSettings, bloomStrength } from './serverVisuals'
import type { Replica } from './replica'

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

const required = { kind: 'mod', id: 'cove', version: '1.0.0', digest: packageData().digest }
function readPlan(packages: unknown[]) {
  const plan = new TextEncoder().encode(
    JSON.stringify({ root: 'cove', roots: { cove: '*' }, packages }),
  )
  const size = new Uint8Array(4)
  new DataView(size.buffer).setUint32(0, plan.length)
  return vi.fn().mockResolvedValueOnce(size).mockResolvedValueOnce(plan)
}
test('rejects oversized plans, duplicate identities, settings, stray bytes and unsafe sources', async () => {
  const signal = new AbortController().signal
  for (const packages of [
    [],
    [required, required],
    [{ ...required, kind: 'script' }],
    [{ ...required, digest: '../data' }],
    [{ ...required, settings: { bloom: 100 } }],
    [{ ...required, files: {} }],
    [{ ...required, github: 'https://github.com.invalid/user/repo' }],
    [{ ...required, github: 'https://github.com/user/repo?token=secret' }],
  ])
    await expect(serverCatalog(readPlan(packages), signal)).rejects.toThrow('cv:serverPacks')
  const read = vi.fn().mockResolvedValueOnce(Uint8Array.of(0, 8, 0, 1))
  await expect(serverCatalog(read, signal)).rejects.toThrow('cv:serverPacks')
  expect(read).toHaveBeenCalledOnce()
})

test('reports every missing dependency with no automatic download or local write', async () => {
  const fetch = vi.fn()
  const open = vi.fn()
  try {
    vi.stubGlobal('fetch', fetch)
    vi.stubGlobal('indexedDB', { databases: async () => [], open })
    const resources = {
      ...required,
      id: 'reef:resource:sea',
      kind: 'resource',
      digest: 'a'.repeat(64),
    }
    const shader = {
      ...required,
      id: 'sun',
      kind: 'shader',
      digest: 'b'.repeat(64),
      github: 'https://github.com/example/sun',
    }
    const missing = [required, resources, shader]
    expect(await serverCatalog(readPlan(missing), new AbortController().signal)).toEqual({
      missing,
    })
    expect(fetch).not.toHaveBeenCalled()
    expect(open).not.toHaveBeenCalled()
  } finally {
    vi.unstubAllGlobals()
  }
})

test('local effect strength stays with this shader across worlds and never applies to an unselected one', () => {
  const values = new Map<string, string>()
  try {
    vi.stubGlobal('localStorage', {
      getItem: (key: string) => values.get(key),
      setItem: (key: string, value: string) => values.set(key, value),
    })
    const guest = {} as Replica
    expect(bloomStrength(guest)).toBe(0)
    const settings = bloomSettings('sun')
    settings.set(30)
    settings.set(200)
    expect(activateBloom(guest, settings)).toBe(30)
    expect(bloomSettings('sun').strength.value).toBe(30)
    settings.set(0)
    expect(bloomStrength(guest)).toBe(0.3)
    expect(activateBloom({} as Replica, bloomSettings('sun'))).toBe(0)
    expect(activateBloom({} as Replica, bloomSettings('moon'))).toBe(50)
  } finally {
    vi.unstubAllGlobals()
  }
})
