///<reference types="svelte" />
;
/** Making a sandbox: a name, and a template if the machine has any. Everything else is
   * hermitbox's default for this machine, and hermitbox says which tier it chose. */
import { onMount } from 'svelte'
import { app, refresh, sdk } from '../lib/app.svelte';

;type $$ComponentProps =  { onclose: () => void };function $$render() {

  
  
  

  let { onclose }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ = $props()
  let name = $state(`box-${Math.random().toString(36).slice(2, 6)}`)
  let template = $state('')
  let templates = $state<string[]>([])
  let busy = $state(false)
  let error = $state('')

  onMount(async () => {
    try {
      templates = ((await sdk().templates()) as { name: string }[]).map((t) => t.name)
    } catch {
      templates = []
    }
  })

  async function make(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      // A key beside the name makes this a create, not a lookup by name (the SDK's sandbox()).
      const box = await sdk().sandbox({ name, idempotencyKey: crypto.randomUUID(), ...(template ? { template } : {}) })
      app.selected = box.id
      await refresh()
      onclose()
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
;
async () => {

 { svelteHTML.createElement("div", {     "class":`hb-scrim`,"role":`presentation`,"onclick":(e) => e.target === e.currentTarget && onclose(),});
   { svelteHTML.createElement("form", {     "class":`hb-dialog`,"onsubmit":make,"aria-labelledby":`new-title`,});
     { svelteHTML.createElement("div", { "class":`hb-dialog__bar`,}); { svelteHTML.createElement("span", {   "id":`new-title`,"class":`hb-dialog__title`,});  } }
     { svelteHTML.createElement("div", {   "class":`hb-dialog__body`,"style":`display:grid;gap:14px`,});
       { svelteHTML.createElement("label", { "class":`hb-field`,}); { svelteHTML.createElement("span", { "class":`hb-label`,});  } { svelteHTML.createElement("input", {      "class":`hb-input hb-input--mono`,"bind:value":name,"required":true,"pattern":`[a-z0-9][a-z0-9\\-]*`,});/*Ωignore_startΩ*/() => name = __sveltets_2_any(null);/*Ωignore_endΩ*/} }
      if(templates.length){
         { svelteHTML.createElement("label", { "class":`hb-field`,});
           { svelteHTML.createElement("span", { "class":`hb-label`,});  }
           { svelteHTML.createElement("select", {   "class":`hb-select`,"bind:value":template,});/*Ωignore_startΩ*/() => template = __sveltets_2_any(null);/*Ωignore_endΩ*/ { svelteHTML.createElement("option", {"value":"",});     }  for(let t of __sveltets_2_ensureArray(templates)){ { svelteHTML.createElement("option", {});t; }} }
         }
      }
      if(error){ { svelteHTML.createElement("div", { "class":`hb-banner hb-banner--danger`,}); { svelteHTML.createElement("b", {});   }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});error; } }}
     }
     { svelteHTML.createElement("div", { "class":`hb-dialog__foot`,});
       { svelteHTML.createElement("button", {     "type":`button`,"class":`hb-btn hb-btn--ghost`,"onclick":onclose,});  }
       { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--primary`,"disabled":busy,});busy ? 'creating…' : 'Create'; }
     }
   }
 }
};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const NewSandbox__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type NewSandbox__SvelteComponent_ = ReturnType<typeof NewSandbox__SvelteComponent_>;
/*Ωignore_endΩ*/export default NewSandbox__SvelteComponent_;