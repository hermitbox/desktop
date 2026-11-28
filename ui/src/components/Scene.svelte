<script lang="ts">
  /** One live beach from the design system's engine (`Hermitbox.Scene`). Given `list`, it is the
   * live view: one crab per sandbox, by name, in that sandbox's state. */
  import { onDestroy, onMount } from 'svelte'

  type Crab = { name: string; state: string; data?: unknown }
  type SceneApi = { sync: (l: Crab[]) => void; destroy: () => void }
  let { list = null, options = {}, height = 200 }: { list?: Crab[] | null; options?: Record<string, unknown>; height?: number } =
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
</script>

<div bind:this={el} class="scene" style:height="{height}px"></div>

<style>
  .scene { position: relative; width: 100%; }
</style>
