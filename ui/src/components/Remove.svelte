<script lang="ts">
  /** Removing Hermitbox from this machine: what goes, the command that does the same, and what
   * happened, then the app quits and its own files go. `button` shows only the opener, for the
   * setup screen; otherwise it is a card. */
  import { app } from '../lib/app.svelte'
  import { type Progress, quit, type Uninstalled, uninstall } from '../lib/bridge'

  let { button = false }: { button?: boolean } = $props()
  let open = $state(false)
  let phase = $state<'asking' | 'removing' | 'done'>('asking')
  let steps = $state<Progress[]>([])
  let outcome = $state<Uninstalled | null>(null)

  const what = $derived(
    app.info?.layer === 'wsl'
      ? 'hermitbox and the Hermitbox WSL distribution'
      : app.info?.layer === 'lima'
        ? 'hermitbox and the Linux VM the app made'
        : 'hermitbox with its service and command',
  )

  async function remove() {
    phase = 'removing'
    steps = []
    outcome = await uninstall((p) => steps.push(p)).catch((e) => ({
      removed: [],
      after: [],
      left: [],
      failed: [String(e)],
    }))
    phase = 'done'
  }

  const groups = $derived(
    outcome
      ? ([
          ['Removed', outcome.removed],
          ['Removed once Hermitbox closes', outcome.after],
          ['Left in place', outcome.left],
          ['Failed', outcome.failed],
        ] as const)
      : [],
  )
</script>

{#if button}
  <button class="hb-btn hb-btn--ghost" onclick={() => (open = true)}>Remove Hermitbox…</button>
{:else}
  <div class="hb-card">
    <div class="hb-card__bar">
      <span class="hb-card__title">Remove Hermitbox</span>
      <button class="hb-btn hb-btn--danger hb-btn--sm" onclick={() => (open = true)}>Remove Hermitbox…</button>
    </div>
    <div class="hb-card__body body">
      <p class="muted">
        Removes every sandbox and its data, {what}, your agents’ hermitbox connections,
        this app’s data and logs, and the app itself. The same, from a terminal:
      </p>
      <code class="hb-code-inline">{app.info?.uninstall ?? ''}</code>
    </div>
  </div>
{/if}

{#if open}
  <div class="hb-scrim" role="presentation">
    <div class="hb-dialog" role="dialog" aria-labelledby="remove-title">
      <div class="hb-dialog__bar">
        <span id="remove-title" class="hb-dialog__title">
          {phase === 'done' ? 'Hermitbox is removed' : 'Remove Hermitbox and every sandbox?'}
        </span>
      </div>
      <div class="hb-dialog__body body">
        {#if phase === 'asking'}
          <p>Every sandbox and its data, {what}, your agents’ hermitbox connections, this app’s data and logs, and the app itself. This can’t be undone.</p>
        {:else if phase === 'removing'}
          <ol class="steps mono">
            {#each steps as step}<li>{step.detail}</li>{/each}
          </ol>
        {:else}
          {#each groups as [head, items]}
            {#if items.length}
              <b>{head}</b>
              <ul>{#each items as item}<li>{item}</li>{/each}</ul>
            {/if}
          {/each}
        {/if}
      </div>
      <div class="hb-dialog__foot">
        {#if phase === 'asking'}
          <button class="hb-btn hb-btn--ghost" onclick={() => (open = false)}>Cancel</button>
          <button class="hb-btn hb-btn--danger" onclick={remove}>Remove</button>
        {:else if phase === 'done'}
          <button class="hb-btn hb-btn--primary" onclick={() => void quit()}>Close Hermitbox</button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .body { display: grid; gap: var(--space-2); }
  p { margin: 0; }
  ul, .steps { margin: 0; padding-left: var(--space-4); display: grid; gap: var(--space-1); }
  .steps { font-size: 13px; }
</style>
