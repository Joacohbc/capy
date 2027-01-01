<script>
  import { ICONS } from "@/icons/catalog.js";

  let { name, size = 16, title = undefined } = $props();
  const d = $derived(ICONS[name]?.d ?? "");

  $effect(() => {
    if (import.meta.env?.DEV && !Object.hasOwn(ICONS, name)) console.warn(`[icons] unknown icon: ${name}`);
  });
</script>

<svg class="icon" width={size} height={size} viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden={title ? undefined : "true"} role={title ? "img" : undefined}>
  {#if title}<title>{title}</title>{/if}
  <path d={d} />
</svg>

<style>
  .icon { display: block; flex-shrink: 0; }
</style>
