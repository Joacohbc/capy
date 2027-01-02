<script>
  // The whole activity of a local Space, by day.
  import { untrack } from "svelte";
  import { t } from "@/lib/i18n.js";
  import SpaceEvents from "@/control/SpaceEvents.svelte";

  let { isLocal = true, focused = false, focusTick = 0, zoom = 1, onFocusRequest = () => {}, onWatch = () => {}, ...list } = $props();

  // Derived: `focused` is read again with every change of the tab, and would take the focus each time.
  const isFocused = $derived(focused);
  let root = $state(null);

  $effect(() => (isLocal ? untrack(onWatch) : undefined));

  $effect(() => {
    void focusTick;
    if (isFocused && root && !root.contains(document.activeElement)) untrack(() => root.focus({ preventScroll: true }));
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="activity" bind:this={root} tabindex="-1" role="group" aria-label={t("Actividad")} style="zoom:{zoom}" onmousedown={onFocusRequest}>
  {#if isLocal}
    <SpaceEvents {...list} />
  {:else}
    <p>{t("La actividad solo existe en los espacios de esta máquina")}</p>
  {/if}
</div>

<style>
  .activity { position: absolute; inset: 0; display: flex; flex-direction: column; background: var(--bg-card); outline: none; }
  .activity :global(.events) { font-size: 12px; }
  p { margin: auto; padding: 16px; text-align: center; font-size: 12px; color: var(--fg-muted); }
</style>
