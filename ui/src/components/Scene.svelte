<script lang="ts">
  /** One beach from the design system's engine (`Hermitbox.Scene`). Given `list`, it is the live
   * view: one crab per sandbox, by name, in that sandbox's state.
   *
   * Calm by default: the engine is always made `still` (it never starts its own loop) and crabs
   * never wander. The app draws a settled frame, and moves only while something changed: when a
   * sandbox appears, goes or changes state, the beach plays for `SETTLE_MS` at the engine's own 24
   * frames a second, and on until no crab is still arriving or leaving (at most `LONGEST_MS`), then
   * holds still. With reduced motion asked for, or when frames stopped coming (a minimised window)
   * while crabs were still on their way, it settles out of sight and draws only the end. The engine
   * places at most nine crabs, and leaving ones count: once they are gone, the beach syncs again so
   * the sandboxes that found no room get their crabs.
   * `data-crabs` on the beach says how many crabs it held still with, and `data-waiting` how many
   * had yet to take the state asked of them (none, once it has settled). */
  import { onDestroy, onMount } from 'svelte'

  type Crab = { name: string; state: string; data?: unknown }
  type SceneApi = {
    crabs: { name: string; mode?: string; want?: string | null }[]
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
  let last = 0
  let shown = ''

  /** How long the beach moves after a change, the most it moves while crabs are still on their
   * way (a deleted crab's leave and wash take about 4 s), and the engine's own frame time. */
  const SETTLE_MS = 2200
  const LONGEST_MS = 8000
  const FRAME_S = 1 / 24
  /** The engine's modes in which a crab is still on its way in or out; a crab with a `want` has yet
   * to take the state asked of it. */
  const ON_THE_WAY = new Set(['drop', 'peek', 'walk', 'move', 'leave', 'wash', 'flee', 'snap'])

  const moving = () => scene?.crabs.some((c) => ON_THE_WAY.has(c.mode ?? '') || !!c.want) ?? false

  function held() {
    if (!scene) return
    el.dataset.crabs = String(scene.crabs.length)
    el.dataset.waiting = String(scene.crabs.filter((c) => c.want).length)
  }

  const reduced = () => window.matchMedia?.('(prefers-reduced-motion: reduce)').matches ?? false

  /** The engine's time, advanced without drawing: how a change ends, with nothing on screen moving. */
  function settle(ms: number) {
    if (!scene) return
    for (let t = 0; t < LONGEST_MS / 1000 && (t < ms / 1000 || moving()); t += FRAME_S) scene.step(FRAME_S)
    scene.draw()
    held()
    fill()
  }

  /** Syncs again when a listed sandbox has no crab, and plays when that placed one. */
  function fill() {
    if (!scene || !list) return
    const here = new Set(scene.crabs.map((c) => c.name))
    if (list.every((c) => here.has(c.name))) return
    const before = scene.crabs.length
    scene.sync($state.snapshot(list) as Crab[])
    if (scene.crabs.length > before) play()
  }

  /** Plays the beach for `SETTLE_MS`, then stops on a still frame. */
  function play() {
    if (!scene) return
    if (reduced()) return settle(SETTLE_MS)
    until = performance.now() + SETTLE_MS
    last = performance.now() + LONGEST_MS
    if (frame) return
    let drawn = performance.now()
    const tick = (now: number) => {
      if (!scene) return
      if (now - drawn >= FRAME_S * 1000) {
        scene.step(Math.min(0.1, (now - drawn) / 1000))
        scene.draw()
        drawn = now
      }
      frame = now < until || (now < last && moving()) ? requestAnimationFrame(tick) : 0
      // Out of time with crabs still on their way (frames stopped while the window was hidden):
      // they finish out of sight.
      if (!frame) settle(0)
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
