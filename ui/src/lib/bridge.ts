/** The window's way to the app's Rust side: the `fetch` the SDK uses (every request goes through
 * Rust, which adds the project key; the window never holds it), and the app's own commands. Not
 * for API calls themselves: those are the SDK's. */
import { Channel, invoke } from '@tauri-apps/api/core'
import { Hermitbox } from 'hermitbox'

export const PLACEHOLDER_KEY = 'held-by-hermitbox-desktop'

type ApiEvent =
  | { kind: 'head'; status: number; headers: [string, string][] }
  | { kind: 'chunk'; data: string }
  | { kind: 'end' }
  | { kind: 'error'; message: string }

let next = 1

function bytes(base64: string) {
  const text = atob(base64)
  const out = new Uint8Array(text.length)
  for (let i = 0; i < text.length; i++) out[i] = text.charCodeAt(i)
  return out
}

function base64(data: Uint8Array) {
  let text = ''
  for (let at = 0; at < data.length; at += 8192)
    text += String.fromCharCode(...data.subarray(at, at + 8192))
  return btoa(text)
}

async function bodyBytes(
  body: BodyInit | null | undefined,
): Promise<Uint8Array | undefined> {
  if (body == null) return undefined
  return new Uint8Array(await new Response(body).arrayBuffer())
}

/** A `fetch` over the Tauri bridge, streaming the response as Rust receives it. */
export const proxyFetch: typeof fetch = async (input, init = {}) => {
  const request = input instanceof Request ? input : undefined
  const url = request ? request.url : String(input)
  const method = (init.method ?? request?.method ?? 'GET').toUpperCase()
  const headers = [...new Headers(init.headers ?? request?.headers).entries()]
  const body = await bodyBytes(
    init.body ??
      (request && method !== 'GET' ? await request.arrayBuffer() : undefined),
  )
  const id = next++
  const channel = new Channel<ApiEvent>()
  let controller!: ReadableStreamDefaultController<Uint8Array>
  const stream = new ReadableStream<Uint8Array>({
    start: (c) => {
      controller = c
    },
    cancel: () => invoke('api_abort', { id }),
  })
  const head = new Promise<Response>((resolve, reject) => {
    let answered = false
    channel.onmessage = (event) => {
      if (event.kind === 'head') {
        answered = true
        const nullBody =
          event.status === 204 || event.status === 304 || method === 'HEAD'
        resolve(
          new Response(nullBody ? null : stream, {
            status: event.status,
            headers: event.headers,
          }),
        )
      } else if (event.kind === 'chunk') controller.enqueue(bytes(event.data))
      else if (event.kind === 'end') controller.close()
      else {
        const error = new TypeError(event.message)
        if (answered) controller.error(error)
        else reject(error)
      }
    }
  })
  init.signal?.addEventListener('abort', () => invoke('api_abort', { id }), {
    once: true,
  })
  void invoke('api_fetch', {
    request: { id, method, url, headers, body: body ? base64(body) : null },
    onEvent: channel,
  }).catch(() => {})
  return head
}

export type Progress = {
  step: string
  detail: string
  done?: number | null
  total?: number | null
}
export type UpdateChannel = 'stable' | 'nightly'
export type HostInfo = {
  os: string
  arch: string
  layer: 'native' | 'lima' | 'wsl'
  hermitbox: string
  app: string
  /** The command that removes this app and everything it put here. */
  uninstall: string
  update_channel: UpdateChannel
}
/** What an uninstall did (`uninstall::Outcome`). */
export type Uninstalled = {
  removed: string[]
  after: string[]
  left: string[]
  failed: string[]
}
export type AgentRow = {
  agent: string
  name: string
  state: 'connected' | 'found' | 'not-found' | 'needs-remote'
  how: string
}
export type UpdateStatus =
  | { kind: 'up-to-date'; current: string }
  | {
      kind: 'available'
      current: string
      version: string
      target: string
      bytes: number
    }
  | {
      kind: 'manual'
      current: string
      version: string
      target: string
      url: string
      reason: string
    }
export type UpdateProgress = {
  step: string
  detail: string
  done?: number | null
  total?: number | null
}
export type AppliedUpdate = {
  version: string
  target: string
  sha512: string
  bytes: number
}

/** Why setup stopped, in plain words (`HostError::for_window`): what the window offers next
 * (`restart`, `retry` or nothing), what is off meanwhile, and the tool's own words for the
 * details. */
export type Blocked = {
  action: 'restart' | 'retry' | 'none'
  title: string
  detail: string
  off: string | null
  said: string | null
}

export const hostInfo = () => invoke<HostInfo>('host_info')
export async function hostStart(onProgress: (p: Progress) => void) {
  const channel = new Channel<Progress>()
  channel.onmessage = onProgress
  return invoke<{ url: string; installedNow?: boolean }>('host_start', {
    onProgress: channel,
  })
}
export const hostRestart = () => invoke<void>('host_restart')
export async function uninstall(onProgress: (p: Progress) => void) {
  const channel = new Channel<Progress>()
  channel.onmessage = onProgress
  return invoke<Uninstalled>('uninstall', { onProgress: channel })
}
export const quit = () => invoke<void>('quit')
export const hostDoctor = () => invoke<Record<string, unknown>>('host_doctor')
export const agentsList = () => invoke<AgentRow[]>('agents_list')
export const agentConnect = (id: string) =>
  invoke<{ state: AgentRow['state']; open?: string; restart: boolean }>(
    'agent_connect',
    { id },
  )
export const agentDisconnect = (id: string) =>
  invoke<AgentRow['state']>('agent_disconnect', { id })
export const mcpServer = () =>
  invoke<{ command: string; args: string[]; env: [string, string][] }>(
    'mcp_server',
  )
export const openPreview = (url: string, title: string) =>
  invoke<void>('open_preview', { url, title })
export const updateCheck = () => invoke<UpdateStatus>('update_check')
export const updateSetChannel = (channel: UpdateChannel) =>
  invoke<UpdateChannel>('update_set_channel', { channel })
export async function updateInstall(onProgress: (p: UpdateProgress) => void) {
  const channel = new Channel<UpdateProgress>()
  channel.onmessage = onProgress
  return invoke<AppliedUpdate>('update_install', { onProgress: channel })
}

/** The SDK, talking to this machine's hermitbox through Rust. */
export const client = (url: string) =>
  new Hermitbox({ url, key: PLACEHOLDER_KEY, fetch: proxyFetch })
