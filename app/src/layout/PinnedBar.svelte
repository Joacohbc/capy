<script>
  // The side bar of a Space (D74): what is pinned here stays while the tabs change.
  let { width, onResize, children } = $props();

  let bar;
  let live = $state(null);

  function startDrag(e) {
    e.preventDefault();
    const area = bar.parentElement.getBoundingClientRect();
    const move = (ev) => (live = Math.min(0.6, Math.max(0.15, (area.right - ev.clientX) / area.width)));
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-row");
      if (live !== null) onResize(live);
      live = null;
    };
    document.body.classList.add("dragging-row");
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }
</script>

<aside class="sidebar right pinned" data-drop-pinned="" bind:this={bar} style="width:{((live ?? width) * 100).toFixed(2)}%">
  {@render children()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onmousedown={startDrag}></div>
</aside>

<style>
  /* Like the tab beside it, its cards inset themselves by half a gap. */
  aside { position: relative; display: flex; flex-direction: column; flex-shrink: 0; min-width: 0; margin: calc(var(--gap) / -2); border-radius: var(--radius-card); }
  aside > :global(.layout) { flex: 1; min-height: 0; }
  .grip { position: absolute; top: 0; bottom: 0; left: calc(var(--gap) / -2); width: var(--gap); cursor: col-resize; z-index: 3; border-radius: 3px; }
  .grip:hover { background: color-mix(in srgb, var(--accent) 35%, transparent); }
</style>
