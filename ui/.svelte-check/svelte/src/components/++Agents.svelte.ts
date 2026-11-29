///<reference types="svelte" />
;
/** Connect your agent: the design system's three ways in (install line, copy prompt, one-click),
   * and one row per agent found on this machine with its state and one button. Connecting uses
   * the agent's own command or install link and writes no key: `hermitbox mcp` reads the saved
   * credentials. */
import { onMount, tick } from 'svelte'
import { type AgentRow, agentConnect, agentDisconnect, agentsList, mcpServer } from '../lib/bridge'
import { bindCopyText } from '../lib/copy'
import Icon from '../lib/Icon.svelte'
import { AGENT_PROMPT, COPY_PROMPT, INSTALL_LINE } from '../lib/icons';
function $$render() {

  
  
  
  
  
  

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
;
async () => {

 { const $$_section0 = svelteHTML.createElement("section", {  "class":`wrap`,});panel = $$_section0;
   { svelteHTML.createElement("span", { "class":`hb-eyebrow`,});  }
   { svelteHTML.createElement("h1", {   "class":`h1`,"style":`margin:0`,});   }
   { svelteHTML.createElement("p", {   "class":`muted`,"style":`margin:0`,});                 }

   { svelteHTML.createElement("div", { "class":`hb-agent hb-agent--compact`,});
     { svelteHTML.createElement("div", { "class":`hb-agent__row`,}); { svelteHTML.createElement("span", { "class":`hb-agent__label`,});   } { svelteHTML.createElement("div", { "class":`hb-agent__cmd`,}); { svelteHTML.createElement("code", {}); { svelteHTML.createElement("span", { "class":`p`,});  }INSTALL_LINE; } { svelteHTML.createElement("button", {       "type":`button`,"class":`hb-agent__copy`,...__sveltets_2_empty({"data-copy-text":INSTALL_LINE}),"aria-label":`Copy the install line`,}); { const $$_nocI5C = __sveltets_2_ensureComponent(Icon); new $$_nocI5C({ target: __sveltets_2_any(), props: {  "name":`copy`,}});} { svelteHTML.createElement("span", {});  } } } }
     { svelteHTML.createElement("div", { "class":`hb-agent__row`,}); { svelteHTML.createElement("span", { "class":`hb-agent__label`,});    } { svelteHTML.createElement("div", { "class":`hb-agent__prompt`,}); { svelteHTML.createElement("q", {});COPY_PROMPT; } { svelteHTML.createElement("button", {       "type":`button`,"class":`hb-agent__copy hb-agent__copy--primary`,...__sveltets_2_empty({"data-copy-text":AGENT_PROMPT}),"aria-label":`Copy the prompt for your agent`,}); { const $$_nocI5C = __sveltets_2_ensureComponent(Icon); new $$_nocI5C({ target: __sveltets_2_any(), props: {  "name":`copy`,}});} { svelteHTML.createElement("span", {});  } } } }
     { svelteHTML.createElement("div", { "class":`hb-agent__row`,});
       { svelteHTML.createElement("span", { "class":`hb-agent__label`,});     }
       { svelteHTML.createElement("div", { "class":`hb-agent__targets`,});
          for(let [id, name] of __sveltets_2_ensureArray(TARGETS)){
           { svelteHTML.createElement("a", {       "class":`hb-agent__target`,"href":`#${id}`,...__sveltets_2_empty({"data-agent":id}),"onclick":(e) => { e.preventDefault(); void connect(id) },}); { const $$_nocI5C = __sveltets_2_ensureComponent(Icon); new $$_nocI5C({ target: __sveltets_2_any(), props: {  "name":`plug`,}});} { svelteHTML.createElement("small", {});  }name; }
        }
       }
     }
     { svelteHTML.createElement("div", { "class":`hb-agent__foot`,});                                 }
   }

  if(message){ { svelteHTML.createElement("div", {   "class":`hb-banner ${message.ok ? 'hb-banner--sleeping' : 'hb-banner--danger'}`,"role":`status`,});message.text; }}

   { svelteHTML.createElement("div", { "class":`hb-connect`,});
       for(let r of __sveltets_2_ensureArray(shown)){r.agent;
       { svelteHTML.createElement("div", { "class":`hb-connect__item`,});
         { svelteHTML.createElement("span", { "class":`hb-connect__glyph`,}); { const $$_nocI4C = __sveltets_2_ensureComponent(Icon); new $$_nocI4C({ target: __sveltets_2_any(), props: {  "name":`plug`,}});} }
         { svelteHTML.createElement("div", {}); { svelteHTML.createElement("div", { "class":`hb-connect__name`,});r.name; } { svelteHTML.createElement("div", { "class":`hb-connect__meta`,});META[r.state];  r.how; } }
        if(r.state === 'connected'){
           { svelteHTML.createElement("span", {   "class":`hb-row`,"style":`gap:8px`,});
             { svelteHTML.createElement("span", {   "class":`hb-connect__state`,...__sveltets_2_empty({"data-s":`on`}),});  }
             { svelteHTML.createElement("button", {     "class":`hb-btn hb-btn--ghost hb-btn--sm`,"disabled":busy === r.agent,"onclick":() => undo(r.agent),});  }
           }
        }else{
           { svelteHTML.createElement("button", {     "class":`hb-btn hb-btn--secondary hb-btn--sm`,"disabled":busy === r.agent || r.state === 'not-found',"onclick":() => connect(r.agent),}); { const $$_nocI4C = __sveltets_2_ensureComponent(Icon); new $$_nocI4C({ target: __sveltets_2_any(), props: {  "name":`plug`,}});}busy === r.agent ? 'connecting…' : 'connect'; }
        }
       }
    }
   }

   { svelteHTML.createElement("div", { "class":`hb-code`,});
     { svelteHTML.createElement("div", { "class":`hb-code__bar`,}); { svelteHTML.createElement("span", {});    } { svelteHTML.createElement("button", {       "type":`button`,"class":`hb-agent__copy`,...__sveltets_2_empty({"data-copy-text":server}),"aria-label":`Copy the MCP server settings`,}); { const $$_nocI4C = __sveltets_2_ensureComponent(Icon); new $$_nocI4C({ target: __sveltets_2_any(), props: {  "name":`copy`,}});} { svelteHTML.createElement("span", {});  } } }
     { svelteHTML.createElement("pre", {});server; }
   }
 }


};
return { props: {} as Record<string, never>, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Agents__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Agents__SvelteComponent_ = ReturnType<typeof Agents__SvelteComponent_>;
/*Ωignore_endΩ*/export default Agents__SvelteComponent_;