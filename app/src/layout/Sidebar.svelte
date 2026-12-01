<script>
  let { side = "left", width, title, subtitle = "", onResize, actions = null, children } = $props();

  const MIN = 160;
  const MAX = 640;
  let live = $state(null);

  function startDrag(e) {
    e.preventDefault();
    const startX = e.clientX;
    const startWidth = width;
    const sign = side === "left" ? 1 : -1;
    const move = (ev) => (live = Math.min(MAX, Math.max(MIN, startWidth + sign * (ev.clientX - startX))));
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

<aside class="sidebar {side}" style="width:{live ?? width}px">
  <header>
    <div class="titles">
      <span class="title">{title}</span>
      {#if subtitle}<span class="subtitle" title={subtitle}>{subtitle}</span>{/if}
    </div>
    {#if actions}<div class="actions">{@render actions()}</div>{/if}
  </header>
  {@render children()}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="grip" onmousedown={startDrag}></div>
</aside>

<style>
  .sidebar { position: relative; display: flex; flex-direction: column; flex-shrink: 0; min-height: 0; background: var(--bg-panel); }
  .sidebar.left { border-right: 1px solid var(--border); }
  .sidebar.right { border-left: 1px solid var(--border); }
  header { display: flex; align-items: center; gap: 6px; height: 30px; padding: 0 6px 0 10px; flex-shrink: 0; }
  .titles { display: flex; align-items: baseline; gap: 6px; min-width: 0; flex: 1; overflow: hidden; }
  .title { font-size: 11px; font-weight: 700; text-transform: uppercase; letter-spacing: 0.04em; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; flex-shrink: 1; min-width: 0; }
  .subtitle { flex-shrink: 2; min-width: 0; font-size: 11px; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; direction: rtl; text-align: left; }
  .actions { display: flex; align-items: center; gap: 2px; flex-shrink: 0; }
  .actions :global(button) { position: relative; display: grid; place-items: center; background: none; border: 0; width: 24px; height: 24px; border-radius: 4px; color: var(--fg-muted); cursor: pointer; padding: 0; }
  .actions :global(.sep) { width: 1px; height: 14px; background: var(--border); margin: 0 3px; }
  .actions :global(button:hover) { background: var(--bg-hover); color: var(--fg); }
  .actions :global(button.on) { color: var(--fg); box-shadow: inset 0 -2px 0 var(--accent); }
  .grip { position: absolute; top: 0; bottom: 0; width: 6px; cursor: col-resize; z-index: 3; }
  .left .grip { right: -3px; }
  .right .grip { left: -3px; }
  .grip:hover { background: color-mix(in srgb, var(--accent) 50%, transparent); }
</style>
