<script>
  import { hue, initial, spaceIconUrl } from "@/layout/spaceBadge.js";

  let { space, size = 20 } = $props();
  const url = $derived(spaceIconUrl(space));
</script>

{#if url}
  <span class="badge icon" style="width:{size}px; height:{size}px"><img src={url} alt="" width={Math.round(size * 0.8)} height={Math.round(size * 0.8)} draggable="false" /></span>
{:else}
  <span class="badge" style="--hue:{hue(space.name)}; width:{size}px; height:{size}px; font-size:{Math.round(size * 0.55)}px">{initial(space.name)}</span>
{/if}

<style>
  .badge { flex-shrink: 0; display: grid; place-items: center; border-radius: 5px; font-weight: 700; background: hsl(var(--hue) 45% 38%); color: hsl(var(--hue) 80% 92%); }
  .badge.icon { background: var(--bg-active); }
  img { display: block; }
</style>
