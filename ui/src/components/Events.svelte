<script lang="ts">
  /** What happened to the sandbox, newest first, as hermitbox records it (events?follow). */
  import type { Sandbox } from 'hermitbox'
  import { onDestroy, onMount } from 'svelte'

  let { box }: { box: Sandbox } = $props()
  let events = $state<{ id: string | number; kind: string; at: string; data: unknown }[]>([])
  let note = $state('')
  const abort = new AbortController()
  onMount(async () => {
    try {
      for await (const e of box.events({ follow: true, signal: abort.signal })) events = [e, ...events].slice(0, 500)
    } catch (e) {
      if (!abort.signal.aborted) note = e instanceof Error ? e.message : String(e)
    }
  })
  onDestroy(() => abort.abort())
  const time = (at: string) => new Date(at).toLocaleTimeString()
</script>

{#if note}<div class="hb-banner hb-banner--warning"><b>The events stream ended.</b> <code class="hb-code-inline">{note}</code></div>{/if}
<div class="hb-table-wrap">
  <table class="hb-table">
    <thead><tr><th>at</th><th>event</th><th>detail</th></tr></thead>
    <tbody>
      {#each events as e (e.id)}
        <tr><td class="mono">{time(e.at)}</td><td class="mono">{e.kind}</td><td class="mono muted">{e.data ? JSON.stringify(e.data) : ''}</td></tr>
      {:else}
        <tr><td colspan="3" class="muted">No events yet.</td></tr>
      {/each}
    </tbody>
  </table>
</div>
