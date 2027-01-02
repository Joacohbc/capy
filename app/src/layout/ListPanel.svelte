<script>
  // A list of the left side bar in a panel, with room for it: it takes the keyboard like the other panels.
  import { untrack } from "svelte";

  let { label, focused = false, focusTick = 0, zoom = 1, touch = false, onFocusRequest = () => {}, children } = $props();

  // Derived: `focused` is read again with every change of the tab, and would take the focus each time.
  const isFocused = $derived(focused);
  let root = $state(null);

  $effect(() => {
    void focusTick;
    if (!isFocused || !root || root.contains(document.activeElement)) return;
    // On a phone the focus of a text field opens the keyboard over the list.
    untrack(() => ((touch ? null : root.querySelector("input")) ?? root).focus({ preventScroll: true }));
  });
</script>

<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="list-panel" bind:this={root} tabindex="-1" role="group" aria-label={label} style="zoom:{zoom}" onmousedown={onFocusRequest}>
  <div class="column">{@render children()}</div>
</div>

<style>
  .list-panel { position: absolute; inset: 0; display: flex; justify-content: center; background: var(--bg-card); color: var(--fg); outline: none; }
  .column { display: flex; flex: 1; flex-direction: column; min-width: 0; min-height: 0; max-width: 860px; padding-top: 10px; }
</style>
