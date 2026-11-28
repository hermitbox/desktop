<script lang="ts">
  /** One sandbox: its state, tier and guarantees, the lifecycle the design system allows from its
   * state, and tabs for its shell, previews, live numbers and events. */
  import type { Sandbox } from 'hermitbox'
  import { onMount } from 'svelte'
  import { app, refresh, sdk, VALID } from '../lib/app.svelte'
  import Icon from '../lib/Icon.svelte'
  import Events from './Events.svelte'
  import Live from './Live.svelte'
  import Preview from './Preview.svelte'
  import Terminal from './Terminal.svelte'

  let { id }: { id: string } = $props()
  let box = $state<Sandbox | undefined>()
  let tab = $state<'terminal' | 'preview' | 'live' | 'events'>('terminal')
  let busy = $state<string>('')
  let error = $state('')
  let confirming = $state(false)
  const view = $derived(app.sandboxes.find((s) => s.id === id))
  // While a call is in flight the crab shows that action's own state word (Status page).
  // [sprite, word]: the blinking doorway for a lifecycle call, the action's own pose otherwise.
  const ACTING: Record<string, [string, string]> = {
    start: ['starting', 'starting'], stop: ['starting', 'stopping'], sleep: ['starting', 'going to sleep'],
    wake: ['restoring', 'waking'], rest: ['starting', 'resting'], snapshot: ['snapshotting', 'snapshotting'], delete: ['deleting', 'deleting'],
  }
  const sprite = $derived(busy ? ACTING[busy][0] : (view?.state ?? 'creating'))
  const word = $derived(busy ? ACTING[busy][1] : (view?.state ?? 'creating'))

  onMount(async () => {
    try {
      box = await sdk().sandbox(id, { wake: false })
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  })

  const verbs = [
    ['start', 'Start'],
    ['stop', 'Stop'],
    ['sleep', 'Sleep'],
    ['wake', 'Wake'],
    ['rest', 'Rest'],
  ] as const

  async function act(verb: string, run: () => Promise<unknown>) {
    busy = verb
    error = ''
    try {
      await run()
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = ''
      await refresh()
    }
  }
  const lifecycle = (verb: (typeof verbs)[number][0]) => act(verb, () => (box as unknown as Record<string, () => Promise<unknown>>)[verb]())
  const guarantees = $derived(Object.entries(view?.guarantees ?? {}).filter(([, on]) => on).map(([g]) => g))
</script>

{#if view}
  <div class="dh">
    <div class="hb-row" style="gap:14px;flex-wrap:wrap">
      <span class="hb-display" style="font-size:32px;line-height:34px">{view.name || view.id}</span>
      <span class="hb-status" data-state={sprite}><i class="hb-pip"></i>{word}</span>
      {#if view.isolation}<span class="hb-badge">{view.isolation}</span>{/if}
      <span class="hb-row" style="margin-left:auto">
        <button class="hb-btn hb-btn--secondary hb-btn--sm" disabled={!box || !!busy || view.state !== 'running'} onclick={() => act('snapshot', () => box!.snapshot())}><Icon name="snapshot" />Snapshot</button>
        <button class="hb-btn hb-btn--ghost hb-btn--sm" disabled={!box || !!busy} onclick={() => (confirming = true)}>Delete</button>
      </span>
    </div>
    <div class="hb-lifecycle">
      <div class="hb-seg" role="group" aria-label="Lifecycle">
        {#each verbs as [verb, label]}
          <button disabled={!box || !!busy || !(VALID[view.state] ?? []).includes(verb)} onclick={() => lifecycle(verb)}><Icon name={verb} />{busy === verb ? `${ACTING[verb][1]}…` : label}</button>
        {/each}
      </div>
      <span class="hb-eyebrow" title={view.id}>{view.id.slice(0, 8)}{view.node ? ` · node ${String(view.node).slice(0, 8)}` : ''}{guarantees.length ? ` · ${guarantees.join(', ')}` : ''}</span>
    </div>
    {#if error}<div class="hb-banner hb-banner--danger"><b>hermitbox said no.</b> <code class="hb-code-inline">{error}</code></div>{/if}
    <div class="hb-tabs" role="tablist">
      {#each [['terminal', 'Terminal'], ['preview', 'Preview'], ['live', 'Live'], ['events', 'Events']] as [t, label]}
        <button class="hb-tab" role="tab" aria-selected={tab === t} onclick={() => (tab = t as typeof tab)}>{label}{#if t === 'preview' && view.endpoints?.length}<span class="hb-count">{view.endpoints.length}</span>{/if}</button>
      {/each}
    </div>
  </div>
  <div class="pane">
    {#if !box}
      <p class="muted">Opening {view.name || view.id}…</p>
    {:else if tab === 'terminal'}
      {#if view.state === 'running'}<Terminal {box} name={view.name || view.id} />{:else}<p class="muted">The shell opens when the sandbox is running. It is {view.state}.</p>{/if}
    {:else if tab === 'preview'}
      <Preview {box} {view} />
    {:else if tab === 'live'}
      <Live {box} />
    {:else}
      <Events {box} />
    {/if}
  </div>
{/if}

{#if confirming && view}
  <div class="hb-scrim" role="presentation">
    <div class="hb-dialog" role="dialog" aria-labelledby="del-title">
      <div class="hb-dialog__bar"><span id="del-title" class="hb-dialog__title">Delete {view.name || view.id}?</span></div>
      <div class="hb-dialog__body"><p style="margin:0">Its files and processes go with it. Snapshots stay.</p></div>
      <div class="hb-dialog__foot">
        <button class="hb-btn hb-btn--ghost" onclick={() => (confirming = false)}>Cancel</button>
        <button class="hb-btn hb-btn--danger" onclick={() => { confirming = false; void act('delete', () => box!.delete()) }}>Delete</button>
      </div>
    </div>
  </div>
{/if}

<style>
  .dh { padding: 18px 24px 0; display: grid; gap: 14px; }
  .pane { padding: 16px 24px 24px; }
</style>
