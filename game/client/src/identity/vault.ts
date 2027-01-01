import { CompactEncrypt, compactDecrypt, base64url, decodeProtectedHeader } from 'jose'
import { generateKey, readPrivateKey, SecretKeyPacket, SecretSubkeyPacket } from 'openpgp'
import { catalog } from '../catalog'
import { pixels, type Profile } from './art'

interface Credentials {
  publicKey: string
  fingerprint: string
  profile: Profile
}
export interface Identity extends Credentials {
  sealed: string
  gpg?: { fingerprint: string; publicKey: string }
}
interface Payload extends Credentials {
  privateKey: string
  gpgPrivate?: string
  algorithm: 'Ed25519'
}
const codec = new TextEncoder()
const alg = 'PBES2-HS512+A256KW'
const enc = 'A256GCM'
const typ = 'cvidentity-v1'
const p2c = 600000
const maxSize = 98304
const { subtle } = crypto
const bytes = (value: string) => new Uint8Array(base64url.decode(value))
export async function fingerprint(key: string) {
  const raw = bytes(key)
  if (raw.length !== 32 || base64url.encode(raw) !== key) throw new Error()
  // Match network::Key::encode and fingerprint. Never use the short code as a key.
  const hash = await subtle.digest('SHA-256', Uint8Array.of(1, ...raw))
  return Array.from(new Uint8Array(hash, 0, 8), (v) => v.toString(16).padStart(2, '0')).join('')
}
function profile({ name, avatar, skin, model, revision }: Profile): Profile {
  if (
    typeof name !== 'string' ||
    !name.trim() ||
    name.length > 32 ||
    !['classic', 'slim'].includes(model) ||
    !Number.isSafeInteger(revision) ||
    revision < 1
  )
    throw new Error()
  pixels(avatar)
  pixels(skin)
  return { name, avatar, skin, model, revision }
}
// Keep the game protocol key and save ownership stable. The OpenPGP user ID
// binds this separate key to the character, independent of the editable name.
async function characterKey(payload: Payload) {
  const name = 'Craftverse ' + payload.publicKey
  if (payload.gpgPrivate === undefined) {
    const pair = await generateKey({
      type: 'ecc',
      curve: 'ed25519Legacy',
      userIDs: [{ name }],
      format: 'object',
    })
    return pair.privateKey
  }
  if (typeof payload.gpgPrivate !== 'string' || payload.gpgPrivate.length > 8192) throw new Error()
  const key = await readPrivateKey({ binaryKey: bytes(payload.gpgPrivate) })
  if (key.getUserIDs().length !== 1 || key.getUserIDs()[0] !== name || key.subkeys.length !== 1)
    throw new Error()
  for (const { keyPacket } of key.getKeys()) {
    if (
      !(keyPacket instanceof SecretKeyPacket || keyPacket instanceof SecretSubkeyPacket) ||
      !keyPacket.isDecrypted() ||
      keyPacket.isDummy()
    )
      throw new Error()
    await keyPacket.validate()
  }
  await key.getSigningKey()
  await key.getEncryptionKey()
  return key
}
async function seal(payload: Payload, password: string): Promise<Identity> {
  if (password.length < 10 || password.length > 256) throw new Error()
  const { publicKey, fingerprint } = payload
  const clean = profile(payload.profile)
  const key = await characterKey(payload)
  const gpg = { fingerprint: key.getFingerprint(), publicKey: key.toPublic().armor() }
  const plaintext = codec.encode(
    JSON.stringify({
      publicKey,
      fingerprint,
      profile: clean,
      privateKey: payload.privateKey,
      gpgPrivate: base64url.encode(key.write()),
      algorithm: 'Ed25519',
    }),
  )
  try {
    const sealed = await new CompactEncrypt(plaintext)
      .setProtectedHeader({ alg, enc, typ })
      .setKeyManagementParameters({ p2c })
      .encrypt(codec.encode(password))
    if (sealed.length > maxSize) throw new Error()
    return { publicKey, fingerprint, profile: clean, sealed, gpg }
  } finally {
    plaintext.fill(0)
  }
}
async function unlock(sealed: string, password: string): Promise<Payload> {
  if (sealed.length > maxSize || password.length > 256) throw new Error()
  const header = decodeProtectedHeader(sealed)
  if (
    header.zip !== undefined ||
    header.typ !== typ ||
    header.alg !== alg ||
    header.enc !== enc ||
    header.p2c !== p2c
  )
    throw new Error()
  const { plaintext } = await compactDecrypt(sealed, codec.encode(password), {
    keyManagementAlgorithms: [alg],
    contentEncryptionAlgorithms: [enc],
    maxPBES2Count: p2c,
    maxDecompressedLength: maxSize,
  })
  try {
    const data: Payload = JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(plaintext))
    if (data.algorithm !== 'Ed25519' || (await fingerprint(data.publicKey)) !== data.fingerprint)
      throw new Error()
    const pub = await subtle.importKey('raw', bytes(data.publicKey), 'Ed25519', false, ['verify'])
    const secret = bytes(data.privateKey)
    if (secret.length !== 48 || base64url.encode(secret) !== data.privateKey) throw new Error()
    const key = await subtle.importKey('pkcs8', secret, 'Ed25519', false, ['sign'])
    const challenge = crypto.getRandomValues(new Uint8Array(32))
    const proof = await subtle.sign('Ed25519', key, challenge)
    if (!(await subtle.verify('Ed25519', pub, proof, challenge))) throw new Error()
    return { ...data, profile: profile(data.profile) }
  } finally {
    plaintext.fill(0)
  }
}

export async function createIdentity(info: Profile, password: string) {
  const pair = await subtle.generateKey('Ed25519', true, ['sign', 'verify'])
  if (!('publicKey' in pair)) throw new Error()
  const publicKey = base64url.encode(new Uint8Array(await subtle.exportKey('raw', pair.publicKey)))
  const privateKey = base64url.encode(
    new Uint8Array(await subtle.exportKey('pkcs8', pair.privateKey)),
  )
  return seal(
    {
      publicKey,
      privateKey,
      algorithm: 'Ed25519',
      fingerprint: await fingerprint(publicKey),
      profile: info,
    },
    password,
  )
}
async function owner(current: Identity, password: string) {
  const data = await unlock(current.sealed, password)
  if (
    data.publicKey !== current.publicKey ||
    data.fingerprint !== current.fingerprint ||
    JSON.stringify(data.profile) !== JSON.stringify(current.profile)
  )
    throw new Error()
  return data
}
export async function editIdentity(current: Identity, info: Profile, password: string) {
  const payload = await owner(current, password)
  return seal(
    { ...payload, profile: { ...info, revision: payload.profile.revision + 1 } },
    password,
  )
}
export async function loadIdentities() {
  const records = await catalog<(Identity | string)[]>('identities', 'readonly', (s) => s.getAll())
  // A broken entry must not hide usable characters or block the login screen.
  const list = records.filter(usable)
  const active = list.find((v) => records.includes(v.publicKey))
  return { list, active }
}
function usable(v: Identity | string): v is Identity {
  if (!v || typeof v === 'string' || typeof v.sealed !== 'string' || v.sealed.length > maxSize)
    return false
  try {
    if (
      decodeProtectedHeader(v.sealed).typ !== typ ||
      !/^[a-f0-9]{16}$/.test(v.fingerprint) ||
      !/^[a-zA-Z0-9_-]{43}$/.test(v.publicKey)
    )
      return false
    profile(v.profile)
    return true
  } catch {
    return false
  }
}

// Check the record again in the same transaction so a stale tab cannot
// remove an edited character or reactivate one that was deleted elsewhere.
export async function selectIdentity(id: Identity) {
  await catalog('identities', 'readwrite', (s) => {
    const request = s.get(id.publicKey)
    request.onsuccess = () => {
      if (request.result?.sealed !== id.sealed) s.transaction.abort()
      else s.put(id.publicKey, 'active')
    }
    return request
  })
}

export async function deleteIdentity(id: Identity) {
  await catalog('identities', 'readwrite', (store) => {
    const record = store.get(id.publicKey)
    const active = store.get('active')
    active.onsuccess = () => {
      if (record.result?.sealed !== id.sealed || record.result.publicKey !== id.publicKey) {
        store.transaction.abort()
        return
      }
      store.delete(id.publicKey)
      if (active.result !== id.publicKey) return
      const remaining = store.getAll()
      remaining.onsuccess = () => {
        const next = remaining.result.find(usable)
        if (next) store.put(next.publicKey, 'active')
        else store.delete('active')
      }
    }
    return record
  })
}
export async function storeIdentity(id: Identity, previous?: Identity) {
  await catalog('identities', 'readwrite', (store) => {
    const request = store.get(id.publicKey)
    request.onsuccess = () => {
      if (
        request.result?.sealed !== previous?.sealed ||
        (previous?.gpg && previous.gpg.fingerprint !== id.gpg?.fingerprint)
      ) {
        store.transaction.abort()
        return
      }
      store.put(id, id.publicKey)
      store.put(id.publicKey, 'active')
    }
    return request
  })
}

export async function exportIdentity(id: Identity, password: string, passphrase: string) {
  const data = await owner(id, password)
  const backup = await seal(data, passphrase)
  if (id.gpg && backup.gpg?.fingerprint !== id.gpg.fingerprint) throw new Error()
  return backup.sealed
}
export function appearance(id: Identity) {
  return JSON.stringify({ version: 1, ...profile(id.profile) })
}

// The preview is already re-encrypted. Nothing is written until confirmation.
export async function preview(file: File, passphrase: string, local: string) {
  if (!file.name.toLowerCase().endsWith('.cvidentity') || !file.size || file.size > maxSize)
    throw new Error()
  const payload = await unlock(await file.text(), passphrase)
  return seal(payload, local)
}

// Only the join transcript may be signed here. The browser supplies the pinned host
// identity and protocol version independently of the incoming challenge.
export async function joinIdentity(publicKey: string, password: string) {
  const { active } = await loadIdentities()
  if (active?.publicKey !== publicKey) throw new Error('cv:joinIdentity')
  const payload = await owner(active, password).catch(() => {
    throw new Error('cv:joinIdentity')
  })
  const raw = bytes(payload.privateKey)
  const key = await subtle.importKey('pkcs8', raw, 'Ed25519', false, ['sign'])
  raw.fill(0)
  const publicBytes = bytes(publicKey)
  const name = codec.encode(payload.profile.name)
  return {
    hello: Uint8Array.of(...publicBytes, name.length, ...name),
    async prove(version: Uint8Array, host: Uint8Array, challenge: Uint8Array) {
      if (version.length !== 2 || host.length !== 32 || challenge.length !== 48)
        throw new Error('cv:transport')
      const message = Uint8Array.of(
        ...codec.encode('Craftverse/join/ed25519'),
        ...version,
        ...host,
        ...challenge.subarray(0, 16),
        1,
        ...publicBytes,
        ...challenge.subarray(16),
      )
      return new Uint8Array(await subtle.sign('Ed25519', key, message))
    },
  }
}
