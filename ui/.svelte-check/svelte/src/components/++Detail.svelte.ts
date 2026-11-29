///<reference types="svelte" />
;
/** One sandbox: its state, tier and guarantees, the lifecycle the design system allows from its
   * state, and tabs for its shell, previews, live numbers and events. */
import type { Sandbox } from 'hermitbox'
import { onMount } from 'svelte'
import { app, refresh, sdk, VALID } from '../lib/app.svelte'
import Icon from '../lib/Icon.svelte'
import Events from './Events.svelte'
import Live from './Live.svelte'
import Preview from './Preview.svelte'
import Terminal from './Terminal.svelte';

;type $$ComponentProps =  { id: string };function $$render() {

  
  
  
  
  
  
  
  
  

  let { id }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ = $props()
  let box = $state<Sandbox | undefined>()
  let wrong: number = 'x'
  let tab = $state<'terminal' | 'preview' | 'live' | 'events'>('terminal')
  let busy = $state<string>('')
  let error = $state('')
  let confirming = $state(false)
  const view = $derived(app.sandboxes.find((s) => s.id === id))
  // While a call is in flight the crab shows that action's own state word (Status page).
  // [sprite, word]: the blinking doorway for a lifecycle call, the action's own pose otherwise.
  const ACTING: Record<string, [string, string]> = {
    start: ['starting', 'starting'], stop: ['starting', 'stopping'], sleep: ['starting', 'going to sleep'],
    wake: ['restoring', 'waking'], rest: ['starting', 'resting'], snapshot: ['snapshotting', 'snapshotting'], delete: ['deleting', 'deleting'],
  }
  const sprite = $derived(busy ? ACTING[busy][0] : (view?.state ?? 'creating'))
  const word = $derived(busy ? ACTING[busy][1] : (view?.state ?? 'creating'))

  onMount(async () => {
    try {
      box = await sdk().sandbox(id, { wake: false })
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    }
  })

  const verbs = [
    ['start', 'Start'],
    ['stop', 'Stop'],
    ['sleep', 'Sleep'],
    ['wake', 'Wake'],
    ['rest', 'Rest'],
  ] as const

  async function act(verb: string, run: () => Promise<unknown>) {
    busy = verb
    error = ''
    try {
      await run()
    } catch (e) {
      error = e instanceof Error ? e.message : String(e)
    } finally {
      busy = ''
      await refresh()
    }
  }
  const lifecycle = (verb: (typeof verbs)[number][0]) => act(verb, () => (box as unknown as Record<string, () => Promise<unknown>>)[verb]())
  const guarantees = $derived(Object.entries(view?.guarantees ?? {}).filter(([, on]) => on).map(([g]) => g))
;
async () => {

if(view){
   { svelteHTML.createElement("div", { "class":`dh`,});
     { svelteHTML.createElement("div", {   "class":`hb-row`,"style":`gap:14px;flex-wrap:wrap`,});
       { svelteHTML.createElement("span", {   "class":`hb-display`,"style":`font-size:32px;line-height:34px`,});view.name || view.id; }
       { svelteHTML.createElement("span", {   "class":`hb-status`,...__sveltets_2_empty({"data-state":sprite}),}); { svelteHTML.createElement("i", { "class":`hb-pip`,}); }word; }
      if(view.isolation){ { svelteHTML.createElement("span", { "class":`hb-badge`,});view.isolation; }}
       { svelteHTML.createElement("span", {   "class":`hb-row`,"style":`margin-left:auto`,});
         { svelteHTML.createElement("button", {     "class":`hb-btn hb-btn--secondary hb-btn--sm`,"disabled":!box || !!busy || view.state !== 'running',"onclick":() => act('snapshot', () => box!.snapshot()),}); { const $$_nocI4C = __sveltets_2_ensureComponent(Icon); new $$_nocI4C({ target: __sveltets_2_any(), props: {  "name":`snapshot`,}});}  }
         { svelteHTML.createElement("button", {     "class":`hb-btn hb-btn--ghost hb-btn--sm`,"disabled":!box || !!busy,"onclick":() => (confirming = true),});  }
       }
     }
     { svelteHTML.createElement("div", { "class":`hb-lifecycle`,});
       { svelteHTML.createElement("div", {     "class":`hb-seg`,"role":`group`,"aria-label":`Lifecycle`,});
          for(let [verb, label] of __sveltets_2_ensureArray(verbs)){
           { svelteHTML.createElement("button", {   "disabled":!box || !!busy || !(VALID[view.state] ?? []).includes(verb),"onclick":() => lifecycle(verb),}); { const $$_nocI4C = __sveltets_2_ensureComponent(Icon); new $$_nocI4C({ target: __sveltets_2_any(), props: {  "name":verb,}});}busy === verb ? `${ACTING[verb][1]}…` : label; }
        }
       }
       { svelteHTML.createElement("span", {   "class":`hb-eyebrow`,"title":view.id,});view.id.slice(0, 8);view.node ? ` · node ${String(view.node).slice(0, 8)}` : '';guarantees.length ? ` · ${guarantees.join(', ')}` : ''; }
     }
    if(error){ { svelteHTML.createElement("div", { "class":`hb-banner hb-banner--danger`,}); { svelteHTML.createElement("b", {});   }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});error; } }}
     { svelteHTML.createElement("div", {   "class":`hb-tabs`,"role":`tablist`,});
        for(let [t, label] of __sveltets_2_ensureArray(([['terminal', 'Terminal'], ['preview', 'Preview'], ['live', 'Live'], ['events', 'Events']]))){
         { svelteHTML.createElement("button", {       "class":`hb-tab`,"role":`tab`,"aria-selected":tab === t,"onclick":() => (tab = t as typeof tab),});label;if(t === 'preview' && view.endpoints?.length){ { svelteHTML.createElement("span", { "class":`hb-count`,});view.endpoints.length; }} }
      }
     }
   }
   { svelteHTML.createElement("div", { "class":`pane`,});
    if(!box){
       { svelteHTML.createElement("p", { "class":`muted`,}); view.name || view.id;  }
    } else if (tab === 'terminal'){
      if(view.state === 'running'){ { const $$_lanimreT1C = __sveltets_2_ensureComponent(Terminal); new $$_lanimreT1C({ target: __sveltets_2_any(), props: {   box,"name":view.name || view.id,}});}}else{ { svelteHTML.createElement("p", { "class":`muted`,});          view.state;  }}
    } else if (tab === 'preview'){
       { const $$_weiverP1C = __sveltets_2_ensureComponent(Preview); new $$_weiverP1C({ target: __sveltets_2_any(), props: {  box,view,}});}
    } else if (tab === 'live'){
       { const $$_eviL1C = __sveltets_2_ensureComponent(Live); new $$_eviL1C({ target: __sveltets_2_any(), props: { box,}});}
    }else{
       { const $$_stnevE1C = __sveltets_2_ensureComponent(Events); new $$_stnevE1C({ target: __sveltets_2_any(), props: { box,}});}
    }
   }
}

if(confirming && view){
   { svelteHTML.createElement("div", {   "class":`hb-scrim`,"role":`presentation`,});
     { svelteHTML.createElement("div", {     "class":`hb-dialog`,"role":`dialog`,"aria-labelledby":`del-title`,});
       { svelteHTML.createElement("div", { "class":`hb-dialog__bar`,}); { svelteHTML.createElement("span", {   "id":`del-title`,"class":`hb-dialog__title`,}); view.name || view.id;  } }
       { svelteHTML.createElement("div", { "class":`hb-dialog__body`,}); { svelteHTML.createElement("p", { "style":`margin:0`,});         } }
       { svelteHTML.createElement("div", { "class":`hb-dialog__foot`,});
         { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--ghost`,"onclick":() => (confirming = false),});  }
         { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--danger`,"onclick":() => { confirming = false; void act('delete', () => box!.delete()) },});  }
       }
     }
   }
}


};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Detail__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Detail__SvelteComponent_ = ReturnType<typeof Detail__SvelteComponent_>;
/*Ωignore_endΩ*/export default Detail__SvelteComponent_;