///<reference types="svelte" />
;
/** One live beach from the design system's engine (`Hermitbox.Scene`). Given `list`, it is the
   * live view: one crab per sandbox, by name, in that sandbox's state. */
import { onDestroy, onMount } from 'svelte';
;

  type Crab = { name: string; state: string; data?: unknown };;
  type SceneApi = { sync: (l: Crab[]) => void; destroy: () => void };
;type $$ComponentProps =  { list?: Crab[] | null; options?: Record<string, unknown>; height?: number };function $$render() {

  
  


  let { list = null, options = {}, height = 200 }:/*Ωignore_startΩ*/$$ComponentProps/*Ωignore_endΩ*/ =
    $props()
  let el: HTMLDivElement
  let scene: SceneApi | undefined

  onMount(() => {
    const H = (window as unknown as { Hermitbox?: { Scene: new (el: HTMLElement, o: Record<string, unknown>) => SceneApi } }).Hermitbox
    if (!H) return
    scene = new H.Scene(el, list ? { crabs: 0, wander: false, labels: true, ...options } : options)
    if (list) scene.sync(list)
  })
  $effect(() => {
    if (scene && list) scene.sync($state.snapshot(list) as Crab[])
  })
  onDestroy(() => scene?.destroy())
;
async () => {

 { const $$_div0 = svelteHTML.createElement("div", {    "class":`scene`,});el = $$_div0;__sveltets_2_ensureType(String, Number, `${height} `); }


};
return { props: {} as any as $$ComponentProps, exports: {}, bindings: __sveltets_$$bindings(''), slots: {}, events: {} }}
const Scene__SvelteComponent_ = __sveltets_2_fn_component($$render());
/*Ωignore_startΩ*/type Scene__SvelteComponent_ = ReturnType<typeof Scene__SvelteComponent_>;
/*Ωignore_endΩ*/export default Scene__SvelteComponent_;