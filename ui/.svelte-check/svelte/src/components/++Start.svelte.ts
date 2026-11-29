///<reference types="svelte" />
;
/** First launch and every launch until hermitbox answers: what is happening, step by step, and
   * on failure what happened, what the system said and what to do. */
import { app, boot } from '../lib/app.svelte'
import Scene from './Scene.svelte';
function $$render() {

  
  
  

  const size = (n?: number | null) => (n == null ? '' : `${(n / 1e6).toFixed(0)} MB`)
  const last = $derived(app.steps.at(-1))
;
async () => {

 { svelteHTML.createElement("section", { "class":`start`,});
   { const $$_enecS1C = __sveltets_2_ensureComponent(Scene); new $$_enecS1C({ target: __sveltets_2_any(), props: {    "height":260,"options":{ time: 'night', crabs: 2, asleep: app.phase === 'failed', px: 3, sky: 0.55, shore: 0.72, fade: '#0A1150' },}});}
   { svelteHTML.createElement("div", { "class":`body`,});
     { svelteHTML.createElement("span", { "class":`hb-eyebrow`,});app.phase === 'failed' ? 'hermitbox did not start' : 'getting hermitbox running'; }
     { svelteHTML.createElement("h1", { "class":`h1`,});app.phase === 'failed' ? 'Something stopped the setup.' : 'Setting up this machine.'; }
     { svelteHTML.createElement("p", { "class":`muted`,});
                  app.info?.layer === 'wsl'
        ? ' (Windows asks once if WSL is off)'
        : '';
     }
     { svelteHTML.createElement("ol", { "class":`steps`,});
         for(let step of __sveltets_2_ensureArray(app.steps)){let i = 1;
         { svelteHTML.createElement("li", {  "class":`mono`,});i === app.steps.length - 1 && app.phase === 'starting';
           { svelteHTML.createElement("span", {   "class":`hb-status`,...__sveltets_2_empty({"data-state":i === app.steps.length - 1 && app.phase === 'starting' ? 'starting' : step.step === 'ready' ? 'running' : 'stopped'}),}); { svelteHTML.createElement("i", { "class":`hb-pip`,}); } }
          step.detail;
          if(step.done != null){ { svelteHTML.createElement("span", { "class":`muted`,});  size(step.done);step.total ? ` of ${size(step.total)}` : ''; }}
         }
      }
     }
    if(last?.total && last.done != null && app.phase === 'starting'){
       { svelteHTML.createElement("div", { "class":`hb-meter`,}); { svelteHTML.createElement("i", { });__sveltets_2_ensureType(String, Number, `${Math.min(100, (100 * last.done) / last.total)} `); } }
    }
    if(app.phase === 'failed'){
       { svelteHTML.createElement("div", {   "class":`hb-banner hb-banner--danger`,"role":`alert`,});
         { svelteHTML.createElement("div", {});
           { svelteHTML.createElement("b", {});       }
           { svelteHTML.createElement("pre", { "class":`hb-code-inline said`,});app.error; }
           { svelteHTML.createElement("p", {});                  { svelteHTML.createElement("span", { "class":`mono`,});  }  }
         }
       }
       { svelteHTML.createElement("button", {   "class":`hb-btn hb-btn--primary`,"onclick":() => boot(),});  }
    }
   }
 }


};
return { props: {} as Record<string, never>, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Start__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Start__SvelteComponent_ = ReturnType<typeof Start__SvelteComponent_>;
/*Ωignore_endΩ*/export default Start__SvelteComponent_;