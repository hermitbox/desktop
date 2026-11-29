///<reference types="svelte" />
;
/** What this machine can do, as `hermitbox doctor --json` says: each tier on or off, why, and
   * what would turn it on. Shown as hermitbox reports it, never guessed. */
import { onMount } from 'svelte'
import { app } from '../lib/app.svelte'
import { hostDoctor } from '../lib/bridge';
function $$render() {

  
  
  
  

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
;
async () => {

 { svelteHTML.createElement("section", { "class":`wrap`,});
   { svelteHTML.createElement("span", { "class":`hb-eyebrow`,});  }
   { svelteHTML.createElement("h1", {   "class":`h1`,"style":`margin:0`,});     }
   { svelteHTML.createElement("p", {   "class":`muted`,"style":`margin:0`,});
    app.info?.layer === 'native' ? 'hermitbox runs on this Linux machine as your own user.' : app.info?.layer === 'lima' ? 'hermitbox runs in a Linux VM the app made with Lima.' : 'hermitbox runs in the app’s own WSL2 distribution.';
      (app.readyMs / 1000).toFixed(1);   
   }
  if(error){ { svelteHTML.createElement("div", { "class":`hb-banner hb-banner--danger`,}); { svelteHTML.createElement("b", {});     }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});error; } }}
  if(rows.length){
     { svelteHTML.createElement("div", { "class":`hb-table-wrap`,});
       { svelteHTML.createElement("table", { "class":`hb-table`,});
         { svelteHTML.createElement("thead", {}); { svelteHTML.createElement("tr", {}); { svelteHTML.createElement("th", {});  } { svelteHTML.createElement("th", {});  } { svelteHTML.createElement("th", {});  } { svelteHTML.createElement("th", {});    } } }
         { svelteHTML.createElement("tbody", {});
            for(let r of __sveltets_2_ensureArray(rows)){
             { svelteHTML.createElement("tr", {}); { svelteHTML.createElement("td", { "class":`mono`,});r.name; } { svelteHTML.createElement("td", {});if(r.on === undefined){ { svelteHTML.createElement("span", { "class":`hb-badge`,});  }} else if (r.on){ { svelteHTML.createElement("span", { "class":`hb-badge hb-badge--running`,});  }}else{ { svelteHTML.createElement("span", { "class":`hb-badge`,});  }} } { svelteHTML.createElement("td", {});r.why; } { svelteHTML.createElement("td", { "class":`mono`,});r.action; } }
          }
         }
       }
     }
  } else if (doctor){
     { svelteHTML.createElement("pre", {   "class":`hb-code`,"style":`padding:14px;overflow:auto`,});JSON.stringify(doctor, null, 2); }
  }
 }


};
return { props: {} as Record<string, never>, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Machine__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Machine__SvelteComponent_ = ReturnType<typeof Machine__SvelteComponent_>;
/*Ωignore_endΩ*/export default Machine__SvelteComponent_;