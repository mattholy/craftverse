import { CompactEncrypt, compactDecrypt, base64url, decodeProtectedHeader } from 'jose'
import { catalog } from '../catalog'
import { pixels, type Profile } from './art'

interface Credentials {
  publicKey: string
  fingerprint: string
  profile: Profile
}
export interface Identity extends Credentials {
  sealed: string
}
interface Payload extends Credentials {
  privateKey: string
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
async function seal(payload: Payload, password: string): Promise<Identity> {
  if (password.length < 10 || password.length > 256) throw new Error()
  const { publicKey, fingerprint } = payload
  const clean = profile(payload.profile)
  const plaintext = codec.encode(
    JSON.stringify({
      publicKey,
      fingerprint,
      profile: clean,
      privateKey: payload.privateKey,
      algorithm: 'Ed25519',
    }),
  )
  try {
    const sealed = await new CompactEncrypt(plaintext)
      .setProtectedHeader({ alg, enc, typ })
      .setKeyManagementParameters({ p2c })
      .encrypt(codec.encode(password))
    return { publicKey, fingerprint, profile: clean, sealed }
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
  const list = records.filter((v): v is Identity => typeof v !== 'string')
  const active = list.find((v) => records.includes(v.publicKey))
  return { list, active }
}
export async function selectIdentity(id: Identity) {
  await catalog('identities', 'readwrite', (s) => s.put(id.publicKey, 'active'))
}
export async function storeIdentity(id: Identity, previous?: Identity) {
  await catalog('identities', 'readwrite', (store) => {
    const request = store.get(id.publicKey)
    request.onsuccess = () => {
      if (request.result?.sealed !== previous?.sealed) {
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
  return (await seal(data, passphrase)).sealed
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
