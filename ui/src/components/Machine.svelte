<script lang="ts">
  /** What this machine can do, as `hermitbox doctor --json` says: each tier on or off, why, and
   * what would turn it on. Shown as hermitbox reports it, never guessed. */
  import { onMount } from 'svelte'
  import { app } from '../lib/app.svelte'
  import { hostDoctor } from '../lib/bridge'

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
</script>

<section class="wrap">
  <span class="hb-eyebrow">this machine</span>
  <h1 class="h1" style="margin:0">What this machine can run</h1>
  <p class="muted" style="margin:0">
    {app.info?.layer === 'native' ? 'hermitbox runs on this Linux machine as your own user.' : app.info?.layer === 'lima' ? 'hermitbox runs in a Linux VM the app made with Lima.' : 'hermitbox runs in the app’s own WSL2 distribution.'}
    Ready in {(app.readyMs / 1000).toFixed(1)} s this launch.
  </p>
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
</section>

<style>
  .wrap { max-width: 980px; margin: 0 auto; padding: 32px 24px 64px; display: grid; gap: 16px; }
</style>
