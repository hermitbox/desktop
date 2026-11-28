<script lang="ts">
  import { ICONS, type IconName } from './icons'
  let { name }: { name: IconName } = $props()
</script>

<svg class="hb-icon" width="12" height="12" viewBox="0 0 12 12" shape-rendering="crispEdges" aria-hidden="true"><path fill="currentColor" d={ICONS[name]} /></svg>
