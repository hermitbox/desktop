<script lang="ts">
  /** What this machine can do, as `hermitbox doctor --json` says: each tier on or off, why, and
   * what would turn it on. Shown as hermitbox reports it, never guessed. Also shows this desktop
   * app's version and update state from dl.hbx.sh, with no new settings, and how to remove it all
   * (`Remove`). */
  import { onMount } from 'svelte'
  import { app, checkUpdates, installUpdate, setUpdateChannel } from '../lib/app.svelte'
  import { hostDoctor } from '../lib/bridge'
  import Remove from './Remove.svelte'

  let doctor = $state<Record<string, unknown> | null>(null)
  let error = $state('')
  onMount(async () => {
    try {
      doctor = await hostDoctor()
    } catch (e) {
      error = String(e)
    }
  })
  type Row = { name: string; on?: boolean; why?: string; action?: string }
  const rows = $derived.by((): Row[] => {
    const tiers = doctor?.tiers ?? doctor?.capabilities
    if (!tiers || typeof tiers !== 'object') return []
    const entries = Array.isArray(tiers) ? tiers.map((t) => [String((t as Row).name ?? ''), t]) : Object.entries(tiers)
    return entries.map(([name, t]) => {
      const v = (t ?? {}) as Record<string, unknown>
      const on = typeof v.on === 'boolean' ? v.on : typeof v.available === 'boolean' ? v.available : typeof v.enabled === 'boolean' ? v.enabled : undefined
      return { name: String(name), on, why: String(v.reason ?? v.evidence ?? v.because ?? ''), action: String(v.action ?? v.enable ?? '') }
    })
  })
  const mb = (n: number) => `${(n / 1e6).toFixed(1)} MB`
  const busy = $derived(app.update.phase === 'installing' || app.update.phase === 'restarting')
  const feedLabel = $derived(app.info?.update_channel === 'nightly' ? 'dl.hbx.sh (nightly)' : 'dl.hbx.sh')
</script>

<section class="wrap">
  <h1 class="h1" style="margin:0">What this machine can run</h1>
  <p class="muted" style="margin:0">
    {app.info?.layer === 'native' ? 'hermitbox runs on this Linux machine as your own user.' : app.info?.layer === 'lima' ? 'hermitbox runs in a Linux VM the app made with Lima.' : 'hermitbox runs in the app’s own WSL2 distribution.'}
  </p>

  <div class="hb-card">
    <div class="hb-card__bar">
      <span class="hb-card__title">Hermitbox Desktop {app.info?.app ?? ''}</span>
      <div class="hb-row">
        {#if app.update.status?.kind === 'available'}
          <button class="hb-btn hb-btn--primary hb-btn--sm" disabled={busy} aria-busy={busy} onclick={() => void installUpdate()}>
            {busy ? (app.update.progress?.detail ?? 'Updating…') : `Update to ${app.update.status.version} and restart`}
          </button>
        {/if}
        {#if app.info}
          <button
            class="hb-btn hb-btn--secondary hb-btn--sm"
            disabled={app.update.phase !== 'idle'}
            onclick={() => void setUpdateChannel(app.info?.update_channel === 'nightly' ? 'stable' : 'nightly')}
          >
            {app.info.update_channel === 'nightly' ? 'Switch to stable' : 'Try nightly'}
          </button>
        {/if}
        <button class="hb-btn hb-btn--secondary hb-btn--sm" disabled={app.update.phase !== 'idle'} aria-busy={app.update.phase === 'checking'} onclick={() => void checkUpdates(false)}>
          {app.update.phase === 'checking' ? 'Checking…' : 'Check for updates'}
        </button>
      </div>
    </div>
    <div class="hb-card__body update-body">
      {#if app.update.phase === 'restarting'}
        <p class="muted" style="margin:0">Update verified and installed. Restarting Hermitbox…</p>
      {:else if app.update.phase === 'installing' && app.update.progress}
        <p class="mono" style="margin:0;font-size:13px">
          {app.update.progress.detail}
          {#if app.update.progress.done != null && app.update.progress.total}
            · {mb(app.update.progress.done)} of {mb(app.update.progress.total)}
          {/if}
        </p>
        {#if app.update.progress.done != null && app.update.progress.total}
          <div class="hb-meter"><i style:width="{Math.min(100, (100 * app.update.progress.done) / app.update.progress.total)}%"></i></div>
        {/if}
      {:else if app.update.status?.kind === 'available'}
        <p class="muted" style="margin:0">
          Version <span class="mono">{app.update.status.version}</span> is on {feedLabel} ({mb(app.update.status.bytes)}).
          Its SHA-512 and ML-DSA-65 statement are checked before anything installs.
        </p>
      {:else if app.update.status?.kind === 'manual'}
        <p class="muted" style="margin:0">
          Version <span class="mono">{app.update.status.version}</span> is on {feedLabel}. {app.update.status.reason}
        </p>
      {:else if app.update.status?.kind === 'up-to-date'}
        <p class="muted" style="margin:0">Up to date with {feedLabel}.</p>
      {:else}
        <p class="muted" style="margin:0">Checks {feedLabel} automatically on launch.</p>
      {/if}
      {#if app.update.error}
        <div class="hb-banner hb-banner--danger" role="alert">
          <div><b>Update refused.</b> <code class="hb-code-inline">{app.update.error}</code></div>
        </div>
      {/if}
    </div>
  </div>

  {#if error}<div class="hb-banner hb-banner--danger"><b>hermitbox doctor did not answer.</b> <code class="hb-code-inline">{error}</code></div>{/if}
  {#if rows.length}
    <div class="hb-table-wrap">
      <table class="hb-table">
        <thead><tr><th>tier</th><th>state</th><th>because</th><th>to turn it on</th></tr></thead>
        <tbody>
          {#each rows as r}
            <tr><td class="mono">{r.name}</td><td>{#if r.on === undefined}<span class="hb-badge">unknown</span>{:else if r.on}<span class="hb-badge hb-badge--running">on</span>{:else}<span class="hb-badge">off</span>{/if}</td><td>{r.why}</td><td class="mono">{r.action}</td></tr>
          {/each}
        </tbody>
      </table>
    </div>
  {:else if doctor}
    <pre class="hb-code" style="padding:14px;overflow:auto">{JSON.stringify(doctor, null, 2)}</pre>
  {/if}

  <Remove />
</section>

<style>
  .wrap { max-width: 980px; margin: 0 auto; padding: 32px 24px 64px; display: grid; gap: 16px; }
  .update-body { display: grid; gap: 10px; }
</style>
