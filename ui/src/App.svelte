<script lang="ts">
  /** The window shell: top bar, page tabs, desktop update button and refusal banner. Not for
   * page contents: each tab renders its own component. */
  import { onMount } from 'svelte'
  import Agents from './components/Agents.svelte'
  import Machine from './components/Machine.svelte'
  import Sandboxes from './components/Sandboxes.svelte'
  import Start from './components/Start.svelte'
  import { app, boot, installUpdate } from './lib/app.svelte'
  import { LOGO } from './lib/icons'

  onMount(() => {
    void boot()
  })
  const pages = [
    ['sandboxes', 'Sandboxes'],
    ['agents', 'Agents'],
    ['machine', 'This machine'],
  ] as const
  const where = $derived(app.info ? { native: 'this machine', lima: 'Linux VM (Lima)', wsl: 'WSL2' }[app.info.layer] : '')
  const updateBusy = $derived(app.update.phase === 'installing' || app.update.phase === 'restarting')
  const updateLabel = $derived.by(() => {
    if (app.update.phase === 'restarting') return 'Restarting…'
    const p = app.update.progress
    if (p?.total && p.done != null) return `Downloading… ${Math.min(100, Math.round((100 * p.done) / p.total))}%`
    return p?.detail || 'Updating…'
  })
</script>

<div class="shell">
  <header class="nav">
    <span class="hb-logo" aria-label="Hermitbox">{@html LOGO}</span>
    {#if app.info}<span class="chip" title="Where hermitbox runs">{where} · hermitbox {app.info.hermitbox}</span>{/if}
    {#if app.phase === 'ready'}
      <div class="hb-tabs" role="tablist" aria-label="Pages">
        {#each pages as [id, label]}
          <button class="hb-tab" role="tab" aria-selected={app.page === id} onclick={() => (app.page = id)}>{label}</button>
        {/each}
      </div>
    {/if}
    <span class="grow"></span>
    {#if updateBusy}
      <button class="hb-btn hb-btn--secondary hb-btn--sm" aria-busy="true" disabled>{updateLabel}</button>
    {:else if app.update.status?.kind === 'available'}
      <button class="hb-btn hb-btn--primary hb-btn--sm" onclick={() => void installUpdate()}>
        Update to {app.update.status.version}
      </button>
    {:else if app.update.status?.kind === 'manual'}
      <button class="hb-btn hb-btn--secondary hb-btn--sm" onclick={() => (app.page = 'machine')}>
        Update {app.update.status.version}
      </button>
    {/if}
    {#if app.phase === 'ready'}<span class="hb-eyebrow">{app.url}</span>{/if}
  </header>
  {#if app.update.error && !app.update.dismissed}
    <div class="hb-banner hb-banner--danger update-alert" role="alert">
      <div><b>Update refused.</b> <code class="hb-code-inline">{app.update.error}</code></div>
      <button class="hb-btn hb-btn--ghost hb-btn--sm" onclick={() => (app.update.dismissed = true)}>Dismiss</button>
    </div>
  {/if}
  <main class="page">
    {#if app.phase !== 'ready'}
      <Start />
    {:else if app.page === 'sandboxes'}
      <Sandboxes />
    {:else if app.page === 'agents'}
      <Agents />
    {:else}
      <Machine />
    {/if}
  </main>
</div>
