///<reference types="svelte" />
;
import { onMount } from 'svelte'
import Agents from './components/Agents.svelte'
import Machine from './components/Machine.svelte'
import Sandboxes from './components/Sandboxes.svelte'
import Start from './components/Start.svelte'
import { app, boot } from './lib/app.svelte'
import { LOGO } from './lib/icons';
function $$render() {

  
  
  
  
  
  
  

  onMount(() => {
    void boot()
  })
  const pages = [
    ['sandboxes', 'Sandboxes'],
    ['agents', 'Agents'],
    ['machine', 'This machine'],
  ] as const
  const where = $derived(app.info ? { native: 'this machine', lima: 'Linux VM (Lima)', wsl: 'WSL2' }[app.info.layer] : '')
;
async () => {

 { svelteHTML.createElement("div", { "class":`shell`,});
   { svelteHTML.createElement("header", { "class":`nav`,});
     { svelteHTML.createElement("span", {   "class":`hb-logo`,"aria-label":`Hermitbox`,}); LOGO; }
    if(app.info){ { svelteHTML.createElement("span", {   "class":`chip`,"title":`Where hermitbox runs`,});where;   app.info.hermitbox; }}
    if(app.phase === 'ready'){
       { svelteHTML.createElement("div", {     "class":`hb-tabs`,"role":`tablist`,"aria-label":`Pages`,});
          for(let [id, label] of __sveltets_2_ensureArray(pages)){
           { svelteHTML.createElement("button", {       "class":`hb-tab`,"role":`tab`,"aria-selected":app.page === id,"onclick":() => (app.page = id),});label; }
        }
       }
    }
     { svelteHTML.createElement("span", { "class":`grow`,}); }
    if(app.phase === 'ready'){ { svelteHTML.createElement("span", { "class":`hb-eyebrow`,});app.url; }}
   }
   { svelteHTML.createElement("main", { "class":`page`,});
    if(app.phase !== 'ready'){
       { const $$_tratS2C = __sveltets_2_ensureComponent(Start); new $$_tratS2C({ target: __sveltets_2_any(), props: {}});}
    } else if (app.page === 'sandboxes'){
       { const $$_sexobdnaS2C = __sveltets_2_ensureComponent(Sandboxes); new $$_sexobdnaS2C({ target: __sveltets_2_any(), props: {}});}
    } else if (app.page === 'agents'){
       { const $$_stnegA2C = __sveltets_2_ensureComponent(Agents); new $$_stnegA2C({ target: __sveltets_2_any(), props: {}});}
    }else{
       { const $$_enihcaM2C = __sveltets_2_ensureComponent(Machine); new $$_enihcaM2C({ target: __sveltets_2_any(), props: {}});}
    }
   }
 }
};
return { props: {} as Record<string, never>, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const App__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type App__SvelteComponent_ = ReturnType<typeof App__SvelteComponent_>;
/*Ωignore_endΩ*/export default App__SvelteComponent_;