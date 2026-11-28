<script lang="ts">
  /** Home: the beach (one crab per sandbox, in its state), the list, and the open sandbox. */
  import { app } from '../lib/app.svelte'
  import Icon from '../lib/Icon.svelte'
  import Detail from './Detail.svelte'
  import NewSandbox from './NewSandbox.svelte'
  import Scene from './Scene.svelte'

  let filter = $state('')
  let making = $state(false)
  const shown = $derived(
    app.sandboxes.filter((s) => !filter || [s.name, s.id, s.state, s.isolation].some((v) => String(v ?? '').includes(filter))),
  )
  const crabs = $derived(app.sandboxes.slice(0, 6).map((s) => ({ name: s.name || s.id, state: s.state, data: { id: s.id } })))
</script>

<div class="view">
  {#if app.sandboxes.length}
    <Scene list={crabs} height={190} options={{ time: 'deep', px: 3, sky: 0.3, shore: 0.45, clouds: 2, fade: '#0A1150' }} />
  {:else}
    <Scene height={190} options={{ time: 'night', crabs: 1, asleep: true, px: 3, sky: 0.45, shore: 0.62, fade: '#0A1150' }} />
  {/if}
  <div class="body">
    <section class="list">
      <div class="head">
        <div class="hb-row" style="justify-content:space-between">
          <h1 class="h2" style="margin:0">Sandboxes</h1>
          <button class="hb-btn hb-btn--primary hb-btn--sm" onclick={() => (making = true)}><Icon name="new" />New</button>
        </div>
        <input class="hb-input" style="height:28px;font-size:13px" placeholder="Filter by name, state or tier" bind:value={filter} />
      </div>
      <div class="rows">
        {#if app.listError}<div class="hb-banner hb-banner--danger"><b>The list did not load.</b> <code class="hb-code-inline">{app.listError}</code></div>{/if}
        {#each shown as s (s.id)}
          <button class="item" aria-current={s.id === app.selected} onclick={() => (app.selected = s.id)}>
            <b>{s.name || s.id}</b>
            <span class="hb-status" data-state={s.state}><i class="hb-pip"></i>{s.state}</span>
            <small title={s.id}>{s.id.slice(0, 8)} · {s.isolation ?? 'tier unknown'}</small>
          </button>
        {:else}
          <div class="hb-empty" style="padding:24px 14px">
            <div class="hb-empty__title">No sandboxes yet</div>
            <p class="muted" style="margin:6px 0 12px">Make one, or ask your agent to.</p>
            <button class="hb-btn hb-btn--secondary hb-btn--sm" onclick={() => (making = true)}><Icon name="new" />New sandbox</button>
          </div>
        {/each}
      </div>
    </section>
    <section class="detail">
      {#if app.selected}
        {#key app.selected}<Detail id={app.selected} />{/key}
      {/if}
    </section>
  </div>
</div>
{#if making}<NewSandbox onclose={() => (making = false)} />{/if}

<style>
  .view { display: grid; grid-template-rows: auto 1fr; height: 100%; }
  .body { display: grid; grid-template-columns: 340px minmax(0, 1fr); min-height: 0; border-top: 1px solid var(--border); }
  .list { border-right: 1px solid var(--border); display: grid; grid-template-rows: auto 1fr; min-height: 0; }
  .head { display: grid; gap: 10px; padding: 14px; border-bottom: 1px solid var(--border); }
  .rows { overflow: auto; }
  .item { all: unset; box-sizing: border-box; width: 100%; display: grid; grid-template-columns: 1fr auto; gap: 2px 10px; padding: 12px 14px; border-bottom: 1px solid var(--border); cursor: pointer; }
  .item:hover { background: var(--surface-hover); }
  .item[aria-current='true'] { background: var(--coral-soft); box-shadow: inset 3px 0 0 var(--coral); }
  .item:focus-visible { outline: 2px solid var(--focus); outline-offset: -2px; }
  .item b { font-weight: 600; font-size: 14px; }
  .item small { font: 11px/16px var(--font-mono); color: var(--ink-muted); grid-column: 1 / -1; }
  .detail { min-height: 0; overflow: auto; }
</style>
