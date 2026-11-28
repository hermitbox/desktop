<script lang="ts">
  /** Making a sandbox: a name, and a template if the machine has any. Everything else is
   * hermitbox's default for this machine, and hermitbox says which tier it chose. */
  import { onMount } from 'svelte'
  import { app, refresh, sdk } from '../lib/app.svelte'

  let { onclose }: { onclose: () => void } = $props()
  let name = $state(`box-${Math.random().toString(36).slice(2, 6)}`)
  let template = $state('')
  let templates = $state<string[]>([])
  let busy = $state(false)
  let error = $state('')

  onMount(async () => {
    try {
      templates = ((await sdk().templates()) as { name: string }[]).map((t) => t.name)
    } catch {
      templates = []
    }
  })

  async function make(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      // A key beside the name makes this a create, not a lookup by name (the SDK's sandbox()).
      const box = await sdk().sandbox({ name, idempotencyKey: crypto.randomUUID(), ...(template ? { template } : {}) })
      app.selected = box.id
      await refresh()
      onclose()
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
</script>

<div class="hb-scrim" role="presentation" onclick={(e) => e.target === e.currentTarget && onclose()}>
  <form class="hb-dialog" onsubmit={make} aria-labelledby="new-title">
    <div class="hb-dialog__bar"><span id="new-title" class="hb-dialog__title">New sandbox</span></div>
    <div class="hb-dialog__body" style="display:grid;gap:14px">
      <label class="hb-field"><span class="hb-label">Name</span><input class="hb-input hb-input--mono" bind:value={name} required pattern="[a-z0-9][a-z0-9\-]*" /></label>
      {#if templates.length}
        <label class="hb-field">
          <span class="hb-label">Template</span>
          <select class="hb-select" bind:value={template}><option value="">none · this machine's default</option>{#each templates as t}<option>{t}</option>{/each}</select>
        </label>
      {/if}
      {#if error}<div class="hb-banner hb-banner--danger"><b>hermitbox refused it.</b> <code class="hb-code-inline">{error}</code></div>{/if}
    </div>
    <div class="hb-dialog__foot">
      <button type="button" class="hb-btn hb-btn--ghost" onclick={onclose}>Cancel</button>
      <button class="hb-btn hb-btn--primary" disabled={busy}>{busy ? 'creating…' : 'Create'}</button>
    </div>
  </form>
</div>
