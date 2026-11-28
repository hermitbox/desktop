<script lang="ts">
  /** Connect your agent: the design system's three ways in (install line, copy prompt, one-click),
   * and one row per agent found on this machine with its state and one button. Connecting uses
   * the agent's own command or install link and writes no key: `hermitbox mcp` reads the saved
   * credentials. */
  import { onMount, tick } from 'svelte'
  import { type AgentRow, agentConnect, agentDisconnect, agentsList, mcpServer } from '../lib/bridge'
  import { bindCopyText } from '../lib/copy'
  import Icon from '../lib/Icon.svelte'
  import { AGENT_PROMPT, COPY_PROMPT, INSTALL_LINE } from '../lib/icons'

  let rows = $state<AgentRow[]>([])
  let busy = $state('')
  let message = $state<{ ok: boolean; text: string } | null>(null)
  let server = $state('')
  let panel: HTMLElement

  async function load() {
    rows = await agentsList()
    const s = await mcpServer()
    server = JSON.stringify({ mcpServers: { hermitbox: { command: s.command, args: s.args, ...(s.env.length ? { env: Object.fromEntries(s.env) } : {}) } } }, null, 2)
    await tick()
    bindCopyText(panel)
  }
  onMount(load)

  const META: Record<AgentRow['state'], string> = {
    connected: 'MCP server · hermitbox',
    found: 'found · not connected',
    'not-found': 'not detected',
    'needs-remote': 'needs a public MCP endpoint',
  }
  // The panel's targets, in the design system's fixed order. Each connects that agent on this
  // machine with its own command. ChatGPT has none: it reaches only a public HTTPS MCP endpoint.
  const TARGETS = [
    ['claude-code', 'Claude'],
    ['cursor', 'Cursor'],
    ['vs-code', 'VS Code'],
    ['codex', 'Codex'],
  ] as const
  const shown = $derived(rows.filter((r) => r.agent !== 'chatgpt'))

  async function connect(id: string) {
    busy = id
    message = null
    try {
      const out = await agentConnect(id)
      const name = rows.find((r) => r.agent === id)?.name ?? id
      message = {
        ok: true,
        text: out.open
          ? `${name} opened its install dialog; confirm it there.`
          : out.restart
            ? `${name} is connected. Restart it to pick up hermitbox.`
            : `${name} is connected. Ask it: make a Hermitbox sandbox and run uname -a in it.`,
      }
    } catch (e) {
      message = { ok: false, text: String(e) }
    } finally {
      busy = ''
      rows = await agentsList()
    }
  }
  async function undo(id: string) {
    busy = id
    try {
      await agentDisconnect(id)
    } catch (e) {
      message = { ok: false, text: String(e) }
    } finally {
      busy = ''
      rows = await agentsList()
    }
  }
</script>

<section class="wrap" bind:this={panel}>
  <span class="hb-eyebrow">agents</span>
  <h1 class="h1" style="margin:0">Connect your agent</h1>
  <p class="muted" style="margin:0">Hermitbox is running on this machine. Connect the agents you use, or let one set itself up.</p>

  <div class="hb-agent hb-agent--compact">
    <div class="hb-agent__row"><span class="hb-agent__label">run it yourself</span><div class="hb-agent__cmd"><code><span class="p">$</span>{INSTALL_LINE}</code><button type="button" class="hb-agent__copy" data-copy-text={INSTALL_LINE} aria-label="Copy the install line"><Icon name="copy" /><span>copy</span></button></div></div>
    <div class="hb-agent__row"><span class="hb-agent__label">or ask your agent</span><div class="hb-agent__prompt"><q>{COPY_PROMPT}</q><button type="button" class="hb-agent__copy hb-agent__copy--primary" data-copy-text={AGENT_PROMPT} aria-label="Copy the prompt for your agent"><Icon name="copy" /><span>copy prompt</span></button></div></div>
    <div class="hb-agent__row">
      <span class="hb-agent__label">or add to your agent</span>
      <div class="hb-agent__targets">
        {#each TARGETS as [id, name]}
          <a class="hb-agent__target" href="#{id}" data-agent={id} onclick={(e) => { e.preventDefault(); void connect(id) }}><Icon name="plug" /><small>add to</small>{name}</a>
        {/each}
      </div>
    </div>
    <div class="hb-agent__foot">the install line and the prompt are for Linux (x86_64 or aarch64), no root, no Docker; here, each agent is added on this machine with its own command, and no key is written</div>
  </div>

  {#if message}<div class="hb-banner {message.ok ? 'hb-banner--sleeping' : 'hb-banner--danger'}" role="status">{message.text}</div>{/if}

  <div class="hb-connect">
    {#each shown as r (r.agent)}
      <div class="hb-connect__item">
        <span class="hb-connect__glyph"><Icon name="plug" /></span>
        <div><div class="hb-connect__name">{r.name}</div><div class="hb-connect__meta">{META[r.state]} · {r.how}</div></div>
        {#if r.state === 'connected'}
          <span class="hb-row" style="gap:8px">
            <span class="hb-connect__state" data-s="on">connected</span>
            <button class="hb-btn hb-btn--ghost hb-btn--sm" disabled={busy === r.agent} onclick={() => undo(r.agent)}>undo</button>
          </span>
        {:else}
          <button class="hb-btn hb-btn--secondary hb-btn--sm" disabled={busy === r.agent || r.state === 'not-found'} onclick={() => connect(r.agent)}><Icon name="plug" />{busy === r.agent ? 'connecting…' : 'connect'}</button>
        {/if}
      </div>
    {/each}
  </div>

  <div class="hb-code">
    <div class="hb-code__bar"><span>any other MCP client</span><button type="button" class="hb-agent__copy" data-copy-text={server} aria-label="Copy the MCP server settings"><Icon name="copy" /><span>copy</span></button></div>
    <pre>{server}</pre>
  </div>
</section>

<style>
  .wrap { max-width: 760px; margin: 0 auto; padding: 32px 24px 64px; display: grid; gap: 16px; }
  pre { margin: 0; padding: 14px; overflow: auto; font: 12px/18px var(--font-mono); }
</style>
