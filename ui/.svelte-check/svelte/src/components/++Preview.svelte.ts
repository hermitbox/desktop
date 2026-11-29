///<reference types="svelte" />
;
/** A sandbox's previews: the ports it exposes, opened in a window of their own, and a field to
   * expose another. */
import type { Sandbox } from 'hermitbox'
import { onMount } from 'svelte'
import type { SandboxView } from '../lib/app.svelte'
import { openPreview } from '../lib/bridge'
import Icon from '../lib/Icon.svelte';

;type $$ComponentProps =  { box: Sandbox; view: SandboxView };function $$render() {

  
  
  
  
  
  

  let { box, view }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ = $props()
  let port = $state(3000)
  let urls = $state<{ port: number | string; url: string }[]>([])
  let error = $state('')
  let busy = $state(false)

  async function load() {
    try {
      const list = (await box.endpoints()) as unknown as { port?: number; url?: string }[]
      urls = (Array.isArray(list) ? list : []).filter((e) => e.url).map((e) => ({ port: e.port ?? '', url: e.url! }))
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  }
  onMount(load)

  async function expose(event: SubmitEvent) {
    event.preventDefault()
    busy = true
    error = ''
    try {
      const url = await box.expose(port)
      if (!urls.some((u) => u.url === url)) urls = [...urls, { port, url }]
      await openPreview(url, `${view.name || view.id} · :${port}`)
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = false
    }
  }
;
async () => {

 { svelteHTML.createElement("div", { "class":`grid`,});
   { svelteHTML.createElement("div", { "class":`hb-card`,});
     { svelteHTML.createElement("div", { "class":`hb-card__bar`,}); { svelteHTML.createElement("span", {});  } { svelteHTML.createElement("b", {});urls.length; } }
     { svelteHTML.createElement("div", {   "class":`hb-card__body`,"style":`padding:0`,});
        for(let u of __sveltets_2_ensureArray(urls)){
         { svelteHTML.createElement("div", { "class":`row`,}); { svelteHTML.createElement("span", { "class":`mono`,}); u.port; } { svelteHTML.createElement("button", {   "class":`hb-link`,"onclick":() => openPreview(u.url, `${view.name || view.id} · :${u.port}`),});  { const $$_nocI5C = __sveltets_2_ensureComponent(Icon); new $$_nocI5C({ target: __sveltets_2_any(), props: {  "name":`link`,}});} } }
      }
         { svelteHTML.createElement("p", {   "class":`muted`,"style":`padding:14px;margin:0`,});             }
      
     }
   }
   { svelteHTML.createElement("form", {   "class":`hb-card`,"onsubmit":expose,});
     { svelteHTML.createElement("div", { "class":`hb-card__bar`,}); { svelteHTML.createElement("span", {});   } }
     { svelteHTML.createElement("div", {   "class":`hb-card__body hb-row`,"style":`padding:14px;gap:10px`,});
       { svelteHTML.createElement("input", {              "class":`hb-input hb-input--mono`,"type":`number`,"min":`1`,"max":`65535`,"bind:value":port,"style":`width:120px`,"aria-label":`Port`,});/*Ωignore_startΩ*/() => port = __sveltets_2_any(null);/*Ωignore_endΩ*/}
       { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--primary hb-btn--sm`,"disabled":busy || view.state !== 'running',});busy ? 'exposing…' : 'Expose and open'; }
     }
    if(error){ { svelteHTML.createElement("div", {   "class":`hb-banner hb-banner--danger`,"style":`margin:0 14px 14px`,}); { svelteHTML.createElement("b", {});  }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});error; } }}
   }
 }


};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Preview__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Preview__SvelteComponent_ = ReturnType<typeof Preview__SvelteComponent_>;
/*Ωignore_endΩ*/export default Preview__SvelteComponent_;