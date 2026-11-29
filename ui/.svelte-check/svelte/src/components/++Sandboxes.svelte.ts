///<reference types="svelte" />
;
/** Home: the beach (one crab per sandbox, in its state), the list, and the open sandbox. */
import { app } from '../lib/app.svelte'
import Icon from '../lib/Icon.svelte'
import Detail from './Detail.svelte'
import NewSandbox from './NewSandbox.svelte'
import Scene from './Scene.svelte';
function $$render() {

  
  
  
  
  
  

  let filter = $state('')
  let making = $state(false)
  const shown = $derived(
    app.sandboxes.filter((s) => !filter || [s.name, s.id, s.state, s.isolation].some((v) => String(v ?? '').includes(filter))),
  )
  const crabs = $derived(app.sandboxes.slice(0, 6).map((s) => ({ name: s.name || s.id, state: s.state, data: { id: s.id } })))
;
async () => {

 { svelteHTML.createElement("div", { "class":`view`,});
  if(app.sandboxes.length){
     { const $$_enecS1C = __sveltets_2_ensureComponent(Scene); new $$_enecS1C({ target: __sveltets_2_any(), props: {      "list":crabs,"height":190,"options":{ time: 'deep', px: 3, sky: 0.3, shore: 0.45, clouds: 2, fade: '#0A1150' },}});}
  }else{
     { const $$_enecS1C = __sveltets_2_ensureComponent(Scene); new $$_enecS1C({ target: __sveltets_2_any(), props: {    "height":190,"options":{ time: 'night', crabs: 1, asleep: true, px: 3, sky: 0.45, shore: 0.62, fade: '#0A1150' },}});}
  }
   { svelteHTML.createElement("div", { "class":`body`,});
     { svelteHTML.createElement("section", { "class":`list`,});
       { svelteHTML.createElement("div", { "class":`head`,});
         { svelteHTML.createElement("div", {   "class":`hb-row`,"style":`justify-content:space-between`,});
           { svelteHTML.createElement("h1", {   "class":`h2`,"style":`margin:0`,});  }
           { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--primary hb-btn--sm`,"onclick":() => (making = true),}); { const $$_nocI6C = __sveltets_2_ensureComponent(Icon); new $$_nocI6C({ target: __sveltets_2_any(), props: {  "name":`new`,}});}  }
         }
         { svelteHTML.createElement("input", {        "class":`hb-input`,"style":`height:28px;font-size:13px`,"placeholder":`Filter by name, state or tier`,"bind:value":filter,});/*Ωignore_startΩ*/() => filter = __sveltets_2_any(null);/*Ωignore_endΩ*/}
       }
       { svelteHTML.createElement("div", { "class":`rows`,});
        if(app.listError){ { svelteHTML.createElement("div", { "class":`hb-banner hb-banner--danger`,}); { svelteHTML.createElement("b", {});     }  { svelteHTML.createElement("code", { "class":`hb-code-inline`,});app.listError; } }}
           for(let s of __sveltets_2_ensureArray(shown)){s.id;
           { svelteHTML.createElement("button", {     "class":`item`,"aria-current":s.id === app.selected,"onclick":() => (app.selected = s.id),});
             { svelteHTML.createElement("b", {});s.name || s.id; }
             { svelteHTML.createElement("span", {   "class":`hb-status`,...__sveltets_2_empty({"data-state":s.state}),}); { svelteHTML.createElement("i", { "class":`hb-pip`,}); }s.state; }
             { svelteHTML.createElement("small", { "title":s.id,});s.id.slice(0, 8);  s.isolation ?? 'tier unknown'; }
           }
        }
           { svelteHTML.createElement("div", {   "class":`hb-empty`,"style":`padding:24px 14px`,});
             { svelteHTML.createElement("div", { "class":`hb-empty__title`,});   }
             { svelteHTML.createElement("p", {   "class":`muted`,"style":`margin:6px 0 12px`,});       }
             { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--secondary hb-btn--sm`,"onclick":() => (making = true),}); { const $$_nocI6C = __sveltets_2_ensureComponent(Icon); new $$_nocI6C({ target: __sveltets_2_any(), props: {  "name":`new`,}});}  }
           }
        
       }
     }
     { svelteHTML.createElement("section", { "class":`detail`,});
      if(app.selected){
        app.selected; { { const $$_liateD3C = __sveltets_2_ensureComponent(Detail); new $$_liateD3C({ target: __sveltets_2_any(), props: {  "id":app.selected,}});}}
      }
     }
   }
 }
if(making){ { const $$_xobdnaSweN0C = __sveltets_2_ensureComponent(NewSandbox); new $$_xobdnaSweN0C({ target: __sveltets_2_any(), props: {  "onclose":() => (making = false),}});}}


};
return { props: {} as Record<string, never>, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Sandboxes__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Sandboxes__SvelteComponent_ = ReturnType<typeof Sandboxes__SvelteComponent_>;
/*Ωignore_endΩ*/export default Sandboxes__SvelteComponent_;