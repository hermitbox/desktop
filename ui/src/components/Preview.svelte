<script lang="ts">
  /** A sandbox's previews: the ports it exposes, opened in a window of their own, and a field to
   * expose another. */
  import type { Sandbox } from 'hermitbox'
  import { onMount } from 'svelte'
  import type { SandboxView } from '../lib/app.svelte'
  import { openPreview } from '../lib/bridge'
  import Icon from '../lib/Icon.svelte'

  let { box, view }: { box: Sandbox; view: SandboxView } = $props()
  let port = $state(3000)
  let urls = $state<{ port: number | string; url: string }[]>([])
  let error = $state('')
  let busy = $state(false)

  async function load() {
    try {
      const list = (await box.endpoints()) as unknown as { port?: number; url?: string }[]
      urls = (Array.isArray(list) ? list : []).filter((e) => e.url).map((e) => ({ port: e.port ?? '', url: e.url! }))
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  }
  onMount(load)

  async function expose(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const url = await box.expose(port)
      if (!urls.some((u) => u.url === url)) urls = [...urls, { port, url }]
      await openPreview(url, `${view.name || view.id} · :${port}`)
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
</script>

<div class="grid">
  <div class="hb-card">
    <div class="hb-card__bar"><span>endpoints</span><b>{urls.length}</b></div>
    <div class="hb-card__body" style="padding:0">
      {#each urls as u}
        <div class="row"><span class="mono">:{u.port}</span><button class="hb-link" onclick={() => openPreview(u.url, `${view.name || view.id} · :${u.port}`)}>preview <Icon name="link" /></button></div>
      {:else}
        <p class="muted" style="padding:14px;margin:0">Nothing exposed yet. Start a server in the terminal, then expose its port.</p>
      {/each}
    </div>
  </div>
  <form class="hb-card" onsubmit={expose}>
    <div class="hb-card__bar"><span>expose a port</span></div>
    <div class="hb-card__body hb-row" style="padding:14px;gap:10px">
      <input class="hb-input hb-input--mono" type="number" min="1" max="65535" bind:value={port} style="width:120px" aria-label="Port" />
      <button class="hb-btn hb-btn--primary hb-btn--sm" disabled={busy || view.state !== 'running'}>{busy ? 'exposing…' : 'Expose and open'}</button>
    </div>
    {#if error}<div class="hb-banner hb-banner--danger" style="margin:0 14px 14px"><b>No preview.</b> <code class="hb-code-inline">{error}</code></div>{/if}
  </form>
</div>

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(300px, 1fr)); gap: 16px; align-items: start; }
  .row { display: flex; justify-content: space-between; align-items: center; padding: 12px 14px; border-bottom: 1px solid var(--border); }
</style>
