/** The window's state: is hermitbox up, which sandboxes exist, which one is open. The list is
 * polled every 2 s (the public API has no project-wide stream yet); the open sandbox streams
 * its own events and metrics. Not for drawing: the components do that. */
import type { Hermitbox, Sandbox } from 'hermitbox'
import {
  client,
  type HostInfo,
  hostInfo,
  hostStart,
  type Progress,
} from './bridge'

export type SandboxView = ReturnType<Sandbox['toJSON']>
export type Page = 'sandboxes' | 'agents' | 'machine'

export const app = $state({
  phase: 'starting' as 'starting' | 'ready' | 'failed',
  steps: [] as Progress[],
  error: '',
  url: '',
  info: null as HostInfo | null,
  sandboxes: [] as SandboxView[],
  listError: '',
  selected: null as string | null,
  page: 'sandboxes' as Page,
  startedAt: performance.now(),
  readyMs: 0,
})

let hb: Hermitbox | undefined
let poller: ReturnType<typeof setInterval> | undefined

export function sdk() {
  if (!hb) throw new Error('hermitbox is not running yet')
  return hb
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
  app.error = ''
  app.steps = []
  app.startedAt = performance.now()
  try {
    app.info = await hostInfo()
    const up = await hostStart((p) => {
      const last = app.steps.at(-1)
      if (last && last.step === p.step) app.steps[app.steps.length - 1] = p
      else app.steps.push(p)
    })
    app.url = up.url
    hb = client(up.url)
    await refresh()
    app.readyMs = Math.round(performance.now() - app.startedAt)
    app.phase = 'ready'
    clearInterval(poller)
    poller = setInterval(refresh, 2000)
  } catch (error) {
    app.error =
      typeof error === 'string'
        ? error
        : error instanceof Error
          ? error.message
          : JSON.stringify(error)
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
