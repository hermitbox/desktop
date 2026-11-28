<script lang="ts">
  /** First launch and every launch until hermitbox answers: what is happening, step by step, and
   * on failure what happened, what the system said and what to do. */
  import { app, boot } from '../lib/app.svelte'
  import Scene from './Scene.svelte'

  const size = (n?: number | null) => (n == null ? '' : `${(n / 1e6).toFixed(0)} MB`)
  const last = $derived(app.steps.at(-1))
</script>

<section class="start">
  <Scene height={260} options={{ time: 'night', crabs: 2, asleep: app.phase === 'failed', px: 3, sky: 0.55, shore: 0.72, fade: '#0A1150' }} />
  <div class="body">
    <span class="hb-eyebrow">{app.phase === 'failed' ? 'hermitbox did not start' : 'getting hermitbox running'}</span>
    <h1 class="h1">{app.phase === 'failed' ? 'Something stopped the setup.' : 'Setting up this machine.'}</h1>
    <p class="muted">
      Nothing to answer. Hermitbox installs as your own user, with no administrator rights{app.info?.layer === 'wsl'
        ? ' (Windows asks once if WSL is off)'
        : ''}.
    </p>
    <ol class="steps">
      {#each app.steps as step, i}
        <li class="mono" class:now={i === app.steps.length - 1 && app.phase === 'starting'}>
          <span class="hb-status" data-state={i === app.steps.length - 1 && app.phase === 'starting' ? 'starting' : step.step === 'ready' ? 'running' : 'stopped'}><i class="hb-pip"></i></span>
          {step.detail}
          {#if step.done != null}<span class="muted"> · {size(step.done)}{step.total ? ` of ${size(step.total)}` : ''}</span>{/if}
        </li>
      {/each}
    </ol>
    {#if last?.total && last.done != null && app.phase === 'starting'}
      <div class="hb-meter"><i style:width="{Math.min(100, (100 * last.done) / last.total)}%"></i></div>
    {/if}
    {#if app.phase === 'failed'}
      <div class="hb-banner hb-banner--danger" role="alert">
        <div>
          <b>hermitbox could not start on this machine.</b>
          <pre class="hb-code-inline said">{app.error}</pre>
          <p>Try again. If it fails the same way, the full log is in the Hermitbox data folder, <span class="mono">hermitbox-up.log</span>.</p>
        </div>
      </div>
      <button class="hb-btn hb-btn--primary" onclick={() => boot()}>Try again</button>
    {/if}
  </div>
</section>

<style>
  .start { display: grid; }
  .body { max-width: var(--prose-max); margin: 0 auto; padding: 0 var(--space-6) var(--space-12); display: grid; gap: var(--space-4); }
  h1 { margin: 0; }
  p { margin: 0; }
  .steps { list-style: none; margin: 0; padding: 0; display: grid; gap: var(--space-2); font-size: 13px; }
  .steps li { display: flex; gap: var(--space-2); align-items: center; color: var(--ink-muted); }
  .steps li.now { color: var(--ink); }
  .said { display: block; white-space: pre-wrap; max-height: 220px; overflow: auto; margin: var(--space-2) 0; }
</style>
