<script lang="ts">
  import { onMount } from 'svelte'
  import Agents from './components/Agents.svelte'
  import Machine from './components/Machine.svelte'
  import Sandboxes from './components/Sandboxes.svelte'
  import Start from './components/Start.svelte'
  import { app, boot } from './lib/app.svelte'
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
    {#if app.phase === 'ready'}<span class="hb-eyebrow">{app.url}</span>{/if}
  </header>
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
