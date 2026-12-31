// Only decimal uint64s are stored in manifests, including for text seeds.
export function validSeed(value: string) {
  return /^\d{1,20}$/.test(value) && BigInt(value) <= 0xffffffffffffffffn
}

export function worldSeed(text: string) {
  const limit = 127
  if (text.length > 2 * limit || Array.from(text).length > limit) return undefined
  if (!text) return String(crypto.getRandomValues(new BigUint64Array(1))[0])
  const decimal = text.replace(/^0+(?=\d)/, '')
  if (validSeed(decimal)) return decimal

  // FNV-1a over the exact UTF-8 bytes, independent of browser locale.
  let hash = 0xcbf29ce484222325n
  for (const byte of new TextEncoder().encode(text))
    hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * 0x100000001b3n)
  return String(hash)
}

export const nameKey = (name: string) => name.normalize('NFKC').toLowerCase()

export function availableName(name: string, worlds: readonly { name: string }[]) {
  const taken = new Set(worlds.map((world) => nameKey(world.name)))
  let candidate = name
  for (let i = 2; taken.has(nameKey(candidate)); i++) {
    const suffix = '-' + i
    // Leave room for the suffix within the manifest's 48 UTF-16 units.
    candidate =
      name
        .slice(0, 48 - suffix.length)
        .replace(/[\ud800-\udbff]$/, '')
        .trimEnd() + suffix
  }
  return candidate
}
