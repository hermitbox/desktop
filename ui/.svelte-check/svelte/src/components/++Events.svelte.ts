///<reference types="svelte" />
;
/** What happened to the sandbox, newest first, as hermitbox records it (events?follow). */
import type { Sandbox } from 'hermitbox'
import { onDestroy, onMount } from 'svelte';

;type $$ComponentProps =  { box: Sandbox };function $$render() {

  
  
  

  let { box }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ = $props()
  let events = $state<{ id: string | number; kind: string; at: string; data: unknown }[]>([])
  let note = $state('')
  const abort = new AbortController()
  onMount(async () => {
    try {
      for await (const e of box.events({ follow: true, signal: abort.signal })) events = [e, ...events].slice(0, 500)
    } catch (e) {
      if (!abort.signal.aborted) note = e instanceof Error ? e.message : String(e)
    }
  })
  onDestroy(() => abort.abort())
  const time = (at: string) => new Date(at).toLocaleTimeString()
;
async () => {

if(note){ { svelteHTML.createElement("div", { "class":`hb-banner hb-banner--warning`,}); { svelteHTML.createElement("b", {});    }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});note; } }}
 { svelteHTML.createElement("div", { "class":`hb-table-wrap`,});
   { svelteHTML.createElement("table", { "class":`hb-table`,});
     { svelteHTML.createElement("thead", {}); { svelteHTML.createElement("tr", {}); { svelteHTML.createElement("th", {});  } { svelteHTML.createElement("th", {});  } { svelteHTML.createElement("th", {});  } } }
     { svelteHTML.createElement("tbody", {});
         for(let e of __sveltets_2_ensureArray(events)){e.id;
         { svelteHTML.createElement("tr", {}); { svelteHTML.createElement("td", { "class":`mono`,});time(e.at); } { svelteHTML.createElement("td", { "class":`mono`,});e.kind; } { svelteHTML.createElement("td", { "class":`mono muted`,});e.data ? JSON.stringify(e.data) : ''; } }
      }
         { svelteHTML.createElement("tr", {}); { svelteHTML.createElement("td", {   "colspan":3,"class":`muted`,});   } }
      
     }
   }
 }
};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Events__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Events__SvelteComponent_ = ReturnType<typeof Events__SvelteComponent_>;
/*Ωignore_endΩ*/export default Events__SvelteComponent_;