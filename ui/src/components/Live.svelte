<script lang="ts">
  /** The sandbox's numbers as they arrive (metrics/stream, one sample per heartbeat): stepped 1px
   * lines in the design system's colours, no fills, no smoothing. An absent number shows as
   * unknown, never as zero. */
  import type { Sandbox } from 'hermitbox'
  import { onDestroy, onMount } from 'svelte'
  import uPlot from 'uplot'
  import 'uplot/dist/uPlot.min.css'

  let { box }: { box: Sandbox } = $props()
  const SERIES = [
    { key: 'cpuCores', label: 'cpu', unit: 'cores', color: '--coral', scale: 1 },
    { key: 'memoryBytes', label: 'memory', unit: 'MiB', color: '--sea', scale: 1 / 1048576 },
    { key: 'dataUsedBytes', label: 'disk', unit: 'MiB', color: '--kraft', scale: 1 / 1048576 },
    { key: 'networkRxBytes', label: 'network in', unit: 'KiB', color: '--glass', scale: 1 / 1024 },
  ] as const
  let hosts: HTMLDivElement[] = []
  let latest = $state<Record<string, number | undefined>>({})
  let note = $state('waiting for the first sample (one per heartbeat)')
  const plots: uPlot[] = []
  const data: number[][][] = SERIES.map(() => [[], []])
  const abort = new AbortController()
  const css = (v: string) => getComputedStyle(document.documentElement).getPropertyValue(v).trim()

  onMount(async () => {
    SERIES.forEach((s, i) => {
      const axis = { stroke: css('--ink-subtle'), grid: { stroke: css('--border'), width: 1 }, ticks: { stroke: css('--border'), width: 1 }, font: `11px ${css('--font-mono')}` }
      plots[i] = new uPlot(
        {
          width: Math.max(240, hosts[i].clientWidth - 16), height: 120, legend: { show: false }, cursor: { show: false },
          // The last two minutes, so one sample is a point in time, not a span of years.
          scales: { x: { time: true, range: (_u, _min, max) => [max - 120, max + 5] } },
          series: [{}, { stroke: css(s.color), width: 1, paths: uPlot.paths.stepped!({ align: 1 }), points: { show: false } }],
          axes: [axis, axis],
        },
        data[i] as uPlot.AlignedData,
        hosts[i],
      )
    })
    try {
      for await (const sample of box.top({ follow: true, signal: abort.signal })) {
        const m = sample.metrics as Record<string, number> | null
        // The sample's own `at` is ISO 8601; the outer one is Postgres's text ("… 17:42:15.79+00").
        const at = typeof (m as { at?: unknown } | null)?.at === 'string' ? (m as unknown as { at: string }).at : sample.at?.replace(' ', 'T').replace(/([+-]\d\d)$/, '$1:00')
        const t = at ? Date.parse(at) / 1000 : Number.NaN
        if (!m || Number.isNaN(t)) continue
        note = ''
        SERIES.forEach((s, i) => {
          const v = typeof m[s.key] === 'number' ? m[s.key] * s.scale : undefined
          latest[s.key] = v
          if (v === undefined) return
          data[i][0].push(t)
          data[i][1].push(v)
          if (data[i][0].length > 240) data[i].forEach((a) => a.shift())
          plots[i].setData(data[i] as uPlot.AlignedData)
        })
      }
    } catch (e) {
      if (!abort.signal.aborted) note = `the stream ended: ${e instanceof Error ? e.message : String(e)}`
    }
  })
  const resize = () => plots.forEach((p, i) => hosts[i] && p.setSize({ width: Math.max(240, hosts[i].clientWidth - 16), height: 120 }))
  $effect(() => {
    window.addEventListener('resize', resize)
    return () => window.removeEventListener('resize', resize)
  })
  onDestroy(() => {
    abort.abort()
    for (const p of plots) p.destroy()
  })
</script>

{#if note}<p class="hb-eyebrow">{note}</p>{/if}
<div class="grid">
  {#each SERIES as s, i}
    <div class="hb-card">
      <div class="hb-card__bar"><span>{s.label}</span><b>{latest[s.key] === undefined ? 'unknown' : `${latest[s.key]!.toFixed(2)} ${s.unit}`}</b></div>
      <div class="hb-card__body plot" class:empty={latest[s.key] === undefined} style="padding:8px" bind:this={hosts[i]}>
        {#if latest[s.key] === undefined}<p class="muted none">No {s.label} samples from hermitbox for this sandbox yet.</p>{/if}
      </div>
    </div>
  {/each}
</div>

<style>
  .grid { display: grid; grid-template-columns: repeat(auto-fill, minmax(340px, 1fr)); gap: 16px; }
  .plot { position: relative; min-height: 136px; }
  .plot.empty :global(.uplot) { visibility: hidden; }
  .none { position: absolute; inset: 0; margin: 0; display: grid; place-items: center; font-size: 13px; }
</style>
