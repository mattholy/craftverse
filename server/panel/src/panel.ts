import {
  computed,
  onMounted,
  onUnmounted,
  provide,
  ref,
  shallowRef,
  watch,
  inject,
  type InjectionKey,
} from 'vue'
import { useI18n } from 'vue-i18n'
import { useDialog, useMessage } from 'naive-ui'
import { localized, type LocalizedText } from '../../../shared/cvpack/locales'
import { local, validSource, verifyGithubManifest } from '../../../shared/cvpack/source'
import zh from '../localization/zh-CN.json'

export type Session = 'guest' | 'change' | 'ready'
export type Section = 'overview' | 'worlds' | 'members' | 'packages' | 'chat' | 'security'
export type Member = {
  id: string
  name: string
  banned: boolean
  online: boolean
  permissions: string[]
}
export type Line = { name: string; text: string; at: number; system: boolean }
export type Upload<Text = string> = {
  id: string
  target: string
  version: string
  kind: 'mod' | 'resource' | 'shader'
  revision: string
  size: number
  info: {
    default_locale: string
    name: Text
    icon: string
    author?: string
    short_desc: Text
    description?: Text | null
    repo?: string
  }
}
export type Slot = {
  number: number
  id: string
  name: string
  seed: string
  mode: 'creative' | 'survival'
  profile: string
  mods: string[]
  resources: string[]
  shaders: string[]
}
export type Status = {
  defaultProfile: string
  active: string | null
  seed: string
  worlds: Slot[]
  revisions: string[]
  externalKeys: string[]
  mods: { id: string; version: string; digest: string }[]
  console: { at: number; code: string; args: Record<string, string> }[]
  members: Member[]
  chat: Line[]
  online: number
  tps: number
  uptime: number
  world: string
  address: string
  profiles: {
    id: string
    active: boolean
    packages: { id: string; version: string; digest: string }[]
  }[]
  resources: { id: string; version: string; enabled: boolean; compatible: boolean }[]
  shaders: { id: string; version: string }[]
  audit: { at: number; action: string; source: string }[]
  auditPending: boolean
  token: boolean
}
export const permissions = {
  build: 'server:permission:build',
  chat: 'server:permission:chat',
} as const

async function post(name: string, payload: object = {}, signal?: AbortSignal) {
  const result = await fetch('./api/' + name, {
    method: 'POST',
    credentials: 'same-origin',
    redirect: 'error',
    cache: 'no-store',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(payload),
    signal:
      signal ??
      AbortSignal.timeout(
        ['export', 'import', 'install', 'update', 'packageFiles'].includes(name) ? 120000 : 30000,
      ),
  })
  if (!result.ok) {
    const code = (await result.json().catch(() => null))?.error
    throw new Error(code || (result.status === 401 ? 'auth' : 'failed'))
  }
  return result
}

export function errorKey(e: unknown) {
  return e instanceof Error && Object.hasOwn(zh.errors, e.message)
    ? 'errors.' + e.message
    : 'errors.failed'
}

function createPanel() {
  const { t, locale } = useI18n()
  const dialog = useDialog()
  const message = useMessage()
  const state = ref<Session>()
  const pending = ref('')
  const issue = ref('')
  const disconnected = ref(false)
  const page = ref<Section>('overview')
  const data = shallowRef<Status>()
  const profile = computed(() => data.value?.profiles.find((x) => x.active))
  const active = computed(() => data.value?.worlds.find((world) => world.id === data.value?.active))
  const samples = ref<number[]>([])
  let source: EventSource | undefined
  let retry = 0
  let disposed = false

  function closeStream() {
    clearTimeout(retry)
    source?.close()
    source = undefined
  }

  function reset() {
    closeStream()
    dialog.destroyAll()
    data.value = undefined
    samples.value = []
    disconnected.value = false
    page.value = 'overview'
    state.value = 'guest'
  }
  function expired() {
    reset()
    issue.value = 'errors.expired'
  }
  function refresh() {
    closeStream()
    if (disposed || state.value !== 'ready') return
    const stream = new EventSource('./api/events')
    source = stream
    stream.addEventListener('status', (event) => {
      if (stream !== source) return
      const status: Status = JSON.parse(event.data)
      // Another admin can switch worlds while a command or moderation dialog is open.
      if (data.value && data.value.active !== status.active) dialog.destroyAll()
      if (!data.value || data.value.active !== status.active || data.value.uptime > status.uptime)
        samples.value = []
      if (data.value?.uptime !== status.uptime || !samples.value.length)
        samples.value = [...samples.value.slice(-39), status.tps]
      data.value = status
      disconnected.value = false
    })
    stream.addEventListener('metrics', (event) => {
      if (stream !== source || !data.value) return
      const { uptime, tps } = JSON.parse(event.data)
      data.value = { ...data.value, uptime, tps }
      samples.value = [...samples.value.slice(-39), tps]
      disconnected.value = false
    })
    stream.addEventListener('expired', () => {
      if (stream === source) expired()
    })
    stream.onerror = async () => {
      if (stream !== source) return
      disconnected.value = true
      // EventSource retries interrupted streams itself. A rejected handshake
      // closes it permanently and hides the HTTP status from JavaScript.
      if (stream.readyState !== EventSource.CLOSED) return
      try {
        const session = await (await post('session')).json()
        if (stream === source && session.state !== 'ready') return expired()
      } catch {
        // The host may still be offline.
      }
      if (stream === source) retry = window.setTimeout(refresh, 3000)
    }
  }
  async function authenticate(
    name: 'session' | 'login' | 'password' | 'logout',
    body: object = {},
  ) {
    if (pending.value) return false
    closeStream()
    pending.value = name
    issue.value = ''
    try {
      const result = await post(name, body)
      if (name === 'logout') reset()
      else {
        state.value = (await result.json()).state as Session
      }
      return true
    } catch (e) {
      if (name === 'session' || (name === 'logout' && errorKey(e) === 'errors.auth')) reset()
      if (name === 'logout' && state.value === 'ready') message.error(t(errorKey(e)))
      else issue.value = errorKey(e)
      return false
    } finally {
      pending.value = ''
      refresh()
    }
  }
  async function githubVersions(source: string, signal: AbortSignal): Promise<string[]> {
    try {
      return await (await post('githubVersions', { github: source }, signal)).json()
    } catch (error) {
      if (errorKey(error) === 'errors.auth') expired()
      throw error
    }
  }
  async function githubPackage(source: string, signal: AbortSignal, current?: string) {
    if (!validSource(source)) throw new Error('github')
    try {
      const response = await post(
        'githubPackage',
        { github: source, current },
        AbortSignal.any([signal, AbortSignal.timeout(100000)]),
      )
      if (response.status === 204) throw new Error('githubCurrent')
      const disposition = response.headers.get('Content-Disposition')
      const name = disposition?.match(/^attachment; filename\*=UTF-8''(.+)$/)?.[1]
      if (!name) throw new Error('packageInvalid')
      const file = new File([await response.arrayBuffer()], decodeURIComponent(name))
      return verifyGithubManifest(await local([file]), file.name, source)
    } catch (error) {
      if (errorKey(error) === 'errors.auth') expired()
      throw error
    }
  }
  async function readPackages(name: 'packageDetails' | 'packageFiles', body: object = {}) {
    try {
      return await (await post(name, body)).json()
    } catch (e) {
      if (errorKey(e) === 'errors.auth') expired()
      else message.error(t(errorKey(e)))
    }
  }

  // Artwork and Markdown stay out of SSE. Share the original dictionaries
  // between management and world selection without a request on locale change.
  const details = shallowRef<Upload<LocalizedText>[]>([])
  watch([() => data.value?.revisions.join(','), page], async ([, current], _, cleanup) => {
    const revisions = data.value?.revisions ?? []
    details.value = details.value.filter((item) => revisions.includes(item.revision))
    if (
      details.value.length === revisions.length ||
      (current !== 'packages' && current !== 'worlds')
    )
      return
    let stale = false
    cleanup(() => {
      stale = true
    })
    const list: Upload<LocalizedText>[] | undefined = await readPackages('packageDetails')
    if (!stale && list) details.value = list.filter((item) => revisions.includes(item.revision))
  })
  const uploads = computed<Upload[]>(() =>
    details.value.map(({ info, ...item }) => {
      const translate = (value: LocalizedText) =>
        localized(value, locale.value, info.default_locale)
      return {
        ...item,
        info: {
          ...info,
          name: translate(info.name),
          short_desc: translate(info.short_desc),
          description: info.description ? translate(info.description) : undefined,
        },
      }
    }),
  )
  type Mutation =
    | 'member'
    | 'create'
    | 'edit'
    | 'import'
    | 'install'
    | 'update'
    | 'uninstall'
    | 'start'
    | 'stop'
    | 'delete'
    | 'resource'
    | 'save'
    | 'restart'
    | 'export'
    | 'chat'
    | 'command'
    | 'token'
  const scoped = new Set<Mutation>([
    'edit',
    'resource',
    'member',
    'save',
    'chat',
    'command',
    'restart',
    'start',
    'stop',
  ])
  async function act(name: Mutation, body: object = {}) {
    if (pending.value || state.value !== 'ready') return
    pending.value = name
    try {
      const result = await post(
        name,
        scoped.has(name) ? { ...body, expectedWorld: data.value?.active ?? null } : body,
      )
      let response: { token?: string; online?: number } = {}
      if (name === 'export') {
        const url = URL.createObjectURL(await result.blob())
        const link = document.createElement('a')
        link.href = url
        const id = 'id' in body ? body.id : data.value?.active
        const world = data.value?.worlds.find((w) => w.id === id)
        link.download =
          (world?.name ?? 'world').replace(/[/\\:*?"<>|]/g, '_') +
          '-' +
          new Date().toISOString().slice(0, 10) +
          '.cvworld'
        link.click()
        setTimeout(() => URL.revokeObjectURL(url), 30000)
      } else if (result.status !== 204) response = await result.json()
      if (name === 'command' && typeof response.online === 'number')
        message.info(t('chat.result', { count: response.online }))
      else if (name !== 'chat') message.success(t('success.' + name))
      return response
    } catch (e) {
      if (errorKey(e) === 'errors.auth') expired()
      else message.error(t(errorKey(e)))
    } finally {
      pending.value = ''
    }
  }
  function confirm(title: string, content: string, run: () => Promise<unknown>, danger = false) {
    const scope = data.value?.active
    dialog.warning({
      title,
      content,
      positiveText: title,
      negativeText: t('common.cancel'),
      positiveButtonProps: { type: danger ? 'error' : 'primary' },
      onPositiveClick: async () => {
        if (data.value?.active !== scope) {
          message.error(t('errors.missing'))
          return
        }
        await run()
      },
    })
  }
  async function copy(value: string) {
    try {
      await navigator.clipboard.writeText(value)
      message.success(t('common.copied'))
    } catch {
      dialog.info({ title: t('errors.copy'), content: value, positiveText: t('common.done') })
    }
  }
  const clock = computed(
    () =>
      new Intl.DateTimeFormat(locale.value, {
        hour12: false,
        hour: '2-digit',
        minute: '2-digit',
        second: '2-digit',
      }),
  )
  function time(ms: number) {
    return clock.value.format(ms)
  }
  onMounted(() => authenticate('session'))
  onUnmounted(() => {
    disposed = true
    closeStream()
  })
  return {
    state,
    pending,
    issue,
    disconnected,
    page,
    data,
    profile,
    active,
    samples,
    refresh,
    authenticate,
    uploads,
    readPackages,
    githubPackage,
    githubVersions,
    act,
    confirm,
    copy,
    time,
  }
}
const key: InjectionKey<ReturnType<typeof createPanel>> = Symbol()
export function panelRoot() {
  const panel = createPanel()
  provide(key, panel)
  return panel
}
export function usePanel() {
  return inject(key)!
}
