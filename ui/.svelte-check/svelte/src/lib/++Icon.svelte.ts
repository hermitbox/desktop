///<reference types="svelte" />
;
import { ICONS, type IconName } from './icons';

;type $$ComponentProps =  { name: IconName };function $$render() {

  
  let { name }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ = $props()
;
async () => {

 { svelteHTML.createElement("svg", {           "class":`hb-icon`,"width":`12`,"height":`12`,"viewBox":`0 0 12 12`,"shape-rendering":`crispEdges`,"aria-hidden":`true`,}); { svelteHTML.createElement("path", {    "fill":`currentColor`,"d":ICONS[name],});} }
};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Icon__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Icon__SvelteComponent_ = ReturnType<typeof Icon__SvelteComponent_>;
/*Ωignore_endΩ*/export default Icon__SvelteComponent_;