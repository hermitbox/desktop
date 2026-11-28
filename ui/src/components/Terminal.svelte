<script lang="ts">
  /** The sandbox's shell: xterm.js on the sandbox agent's terminal, themed from the term- tokens. */
  import { FitAddon } from '@xterm/addon-fit'
  import { Terminal as Xterm } from '@xterm/xterm'
  import '@xterm/xterm/css/xterm.css'
  import type { Sandbox } from 'hermitbox'
  import { onDestroy, onMount } from 'svelte'

  let { box, name }: { box: Sandbox; name: string } = $props()
  let host: HTMLDivElement
  let status = $state('connecting')
  let cleanup: (() => void) | undefined

  const css = (v: string) => getComputedStyle(document.documentElement).getPropertyValue(v).trim()
  function decode(b64: string) {
    const t = atob(b64)
    const out = new Uint8Array(t.length)
    for (let i = 0; i < t.length; i++) out[i] = t.charCodeAt(i)
    return out
  }

  onMount(async () => {
    const term = new Xterm({
      fontFamily: css('--font-mono'),
      fontSize: 13,
      lineHeight: 20 / 13,
      cursorStyle: 'block',
      cursorBlink: false,
      theme: {
        background: css('--term-bg'), foreground: css('--term-ink'), cursor: css('--term-prompt'),
        red: css('--term-error'), green: css('--term-ok'), magenta: css('--term-claw'), yellow: css('--term-box'),
        brightBlack: css('--term-muted'), selectionBackground: css('--sea-soft'),
      },
    })
    const fit = new FitAddon()
    term.loadAddon(fit)
    term.open(host)
    fit.fit()
    try {
      const shell = await box.terminal({ cols: term.cols, rows: term.rows })
      status = 'pty'
      const typed = term.onData((d) => shell.stdin.write(d))
      const resized = term.onResize(({ cols, rows }) => shell.resize(cols, rows))
      const observer = new ResizeObserver(() => fit.fit())
      observer.observe(host)
      cleanup = () => {
        typed.dispose()
        resized.dispose()
        observer.disconnect()
        shell.close()
        term.dispose()
      }
      term.focus()
      for await (const event of shell.events()) {
        const e = event as { type: string; bytes?: string; code?: number }
        if (e.type === 'output' && e.bytes) term.write(decode(e.bytes))
        else if (e.type === 'exit') status = `exit ${(e as { result?: { code?: number } }).result?.code ?? ''}`
      }
      if (!status.startsWith('exit')) status = 'closed'
    } catch (e) {
      status = 'failed'
      term.writeln(`\x1b[31mThe terminal did not open: ${e instanceof Error ? e.message : String(e)}\x1b[0m`)
      cleanup ??= () => term.dispose()
    }
  })
  onDestroy(() => cleanup?.())
</script>

<div class="hb-term">
  <div class="hb-term__bar"><b>{name}</b><span>{box.id}</span><span class="hb-term__end">{status}</span></div>
  <div class="hb-term__body xt" bind:this={host}></div>
</div>

<style>
  .xt { height: 460px; padding: 8px; }
  .xt :global(.xterm) { height: 100%; }
</style>
