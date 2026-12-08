/** The window's state: is hermitbox up, which sandboxes exist, which one is open, and whether a
 * newer version of Hermitbox Desktop is available on dl.hbx.sh. The sandbox list is polled every
 * 2 s (the public API has no project-wide stream yet); the open sandbox streams its own events
 * and metrics. Not for drawing: the components do that. */
import type { Hermitbox, Sandbox } from 'hermitbox'
import {
  type Blocked,
  client,
  type HostInfo,
  hostInfo,
  hostStart,
  type Progress,
  type UpdateChannel,
  type UpdateProgress,
  type UpdateStatus,
  updateCheck,
  updateInstall,
  updateSetChannel,
} from './bridge'

export type SandboxView = ReturnType<Sandbox['toJSON']>
export type Page = 'sandboxes' | 'agents' | 'machine'

const UPDATE_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000

export const app = $state({
  phase: 'starting' as 'starting' | 'ready' | 'failed',
  steps: [] as Progress[],
  error: null as Blocked | null,
  url: '',
  info: null as HostInfo | null,
  sandboxes: [] as SandboxView[],
  listError: '',
  selected: null as string | null,
  page: 'sandboxes' as Page,
  update: {
    phase: 'idle' as 'idle' | 'checking' | 'installing' | 'restarting',
    status: null as UpdateStatus | null,
    progress: null as UpdateProgress | null,
    error: '',
    dismissed: false,
  },
})

let hb: Hermitbox | undefined
let poller: ReturnType<typeof setInterval> | undefined
let updatePoller: ReturnType<typeof setInterval> | undefined

export function sdk() {
  if (!hb) throw new Error('hermitbox is not running yet')
  return hb
}

/** What stopped setup: the host's own `Blocked` as it came, anything else as its text. */
function blocked(error: unknown): Blocked {
  if (
    error &&
    typeof error === 'object' &&
    'title' in error &&
    'action' in error
  )
    return error as Blocked
  return {
    action: 'retry',
    title: 'hermitbox could not start on this machine.',
    detail: '',
    off: null,
    said: errorText(error),
  }
}

function errorText(error: unknown) {
  return typeof error === 'string'
    ? error
    : error instanceof Error
      ? error.message
      : JSON.stringify(error)
}

export async function checkUpdates(quiet = false) {
  if (app.update.phase === 'installing' || app.update.phase === 'restarting')
    return
  app.update.phase = 'checking'
  if (!quiet) {
    app.update.error = ''
    app.update.dismissed = false
  }
  try {
    app.update.status = await updateCheck()
    app.update.error = ''
  } catch (error) {
    if (!quiet) {
      app.update.error = errorText(error)
      app.update.dismissed = false
    }
  } finally {
    if (app.update.phase === 'checking') app.update.phase = 'idle'
  }
}

export async function installUpdate() {
  if (app.update.phase === 'installing' || app.update.phase === 'restarting')
    return
  app.update.phase = 'installing'
  app.update.error = ''
  app.update.dismissed = false
  app.update.progress = null
  try {
    await updateInstall((p) => {
      app.update.progress = p
    })
    app.update.phase = 'restarting'
  } catch (error) {
    app.update.phase = 'idle'
    app.update.progress = null
    app.update.error = errorText(error)
    app.update.dismissed = false
  }
}

export async function setUpdateChannel(channel: UpdateChannel) {
  if (app.update.phase === 'installing' || app.update.phase === 'restarting')
    return
  try {
    const saved = await updateSetChannel(channel)
    if (app.info) app.info = { ...app.info, update_channel: saved }
    app.update.status = null
    app.update.error = ''
    await checkUpdates(false)
  } catch (error) {
    app.update.error = errorText(error)
    app.update.dismissed = false
  }
}

export async function refresh() {
  try {
    const list = await sdk().sandboxes()
    app.sandboxes = list
      .map((s) => s.toJSON())
      .sort((a, b) => String(b.createdAt).localeCompare(String(a.createdAt)))
    app.listError = ''
    if (app.selected && !app.sandboxes.some((s) => s.id === app.selected))
      app.selected = null
    if (!app.selected && app.sandboxes[0]) app.selected = app.sandboxes[0].id
  } catch (error) {
    app.listError = error instanceof Error ? error.message : String(error)
  }
}

export async function boot() {
  app.phase = 'starting'
  app.error = null
  app.steps = []
  try {
    app.info = await hostInfo()
    void checkUpdates(true)
    clearInterval(updatePoller)
    updatePoller = setInterval(() => {
      void checkUpdates(true)
    }, UPDATE_CHECK_INTERVAL_MS)
    const up = await hostStart((p) => {
      const last = app.steps.at(-1)
      if (last && last.step === p.step) app.steps[app.steps.length - 1] = p
      else app.steps.push(p)
    })
    app.url = up.url
    hb = client(up.url)
    await refresh()
    app.phase = 'ready'
    clearInterval(poller)
    poller = setInterval(refresh, 2000)
  } catch (error) {
    app.error = blocked(error)
    app.phase = 'failed'
  }
}

/** The lifecycle transitions the design system enables for each state (Lifecycle page). */
export const VALID: Record<
  string,
  readonly ('start' | 'stop' | 'sleep' | 'wake' | 'rest')[]
> = {
  running: ['stop', 'sleep', 'rest'],
  sleeping: ['wake', 'stop', 'rest'],
  stopped: ['start', 'rest'],
  resting: ['start'],
  failed: ['start'],
}

export const selected = () => app.sandboxes.find((s) => s.id === app.selected)
