<script lang="ts">
  /** One beach from the design system's engine (`Hermitbox.Scene`). Given `list`, it is the live
   * view: one crab per sandbox, by name, in that sandbox's state.
   *
   * Calm by default: the engine is always made `still` (it never starts its own loop) and crabs
   * never wander. The app draws a settled frame, and moves only while something changed: when a
   * sandbox appears, goes or changes state, the beach plays for `SETTLE_MS` at the engine's own 24
   * frames a second, then holds still. With reduced motion asked for, it settles out of sight and
   * draws only the end. */
  import { onDestroy, onMount } from 'svelte'

  type Crab = { name: string; state: string; data?: unknown }
  type SceneApi = {
    sync: (l: Crab[]) => void
    step: (dt: number) => void
    draw: () => void
    destroy: () => void
  }
  let { list = null, options = {}, height = 200 }: { list?: Crab[] | null; options?: Record<string, unknown>; height?: number } =
    $props()
  let el: HTMLDivElement
  let scene: SceneApi | undefined
  let frame = 0
  let observer: ResizeObserver | undefined
  let until = 0
  let shown = ''

  /** How long the beach moves after a change, and the engine's own frame time. */
  const SETTLE_MS = 2200
  const FRAME_S = 1 / 24

  const reduced = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false

  /** The engine's time, advanced without drawing: how a change ends, with nothing on screen moving. */
  function settle(ms: number) {
    if (!scene) return
    for (let t = 0; t < ms / 1000; t += FRAME_S) scene.step(FRAME_S)
    scene.draw()
  }

  /** Plays the beach for `SETTLE_MS`, then stops on a still frame. */
  function play() {
    if (!scene) return
    if (reduced()) return settle(SETTLE_MS)
    until = performance.now() + SETTLE_MS
    if (frame) return
    let last = performance.now()
    const tick = (now: number) => {
      if (!scene) return
      if (now - last >= FRAME_S * 1000) {
        scene.step(Math.min(0.1, (now - last) / 1000))
        scene.draw()
        last = now
      }
      frame = now < until ? requestAnimationFrame(tick) : 0
    }
    frame = requestAnimationFrame(tick)
  }

  onMount(() => {
    const H = (window as unknown as { Hermitbox?: { Scene: new (el: HTMLElement, o: Record<string, unknown>) => SceneApi } }).Hermitbox
    if (!H) return
    const base = list ? { crabs: 0, labels: true } : {}
    scene = new H.Scene(el, { ...base, ...options, still: true, wander: false })
    if (list) {
      shown = JSON.stringify(list.map((c) => [c.name, c.state]))
      scene.sync($state.snapshot(list) as Crab[])
    }
    settle(SETTLE_MS)
    // A resize clears the canvas, and a still engine doesn't draw again by itself. The engine's
    // own observer resizes first: it was made first, and observers run in that order.
    observer = new ResizeObserver(() => scene?.draw())
    observer.observe(el)
  })
  $effect(() => {
    if (!scene || !list) return
    const now = JSON.stringify(list.map((c) => [c.name, c.state]))
    if (now === shown) return
    shown = now
    scene.sync($state.snapshot(list) as Crab[])
    play()
  })
  onDestroy(() => {
    cancelAnimationFrame(frame)
    observer?.disconnect()
    scene?.destroy()
    scene = undefined
  })
</script>

<div bind:this={el} class="scene" style:height="{height}px"></div>

<style>
  .scene { position: relative; width: 100%; }
</style>
