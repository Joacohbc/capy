<script>
  // Undecorated windows lose the WM borders; these thin edges hand resizing back to the compositor.
  import { isWebMode } from "@/lib/ipc.js";
  import { getCurrentWindow } from "@/lib/window.js";

  const web = isWebMode();
  const EDGES = ["North", "South", "East", "West", "NorthEast", "NorthWest", "SouthEast", "SouthWest"];
  const win = getCurrentWindow();

  function start(e, direction) {
    if (e.button !== 0) return;
    e.preventDefault();
    win.startResizeDragging(direction).catch(() => {});
  }
</script>

{#if !web}
{#each EDGES as edge (edge)}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="edge {edge}" onmousedown={(e) => start(e, edge)}></div>
{/each}
{/if}

<style>
  .edge { position: fixed; z-index: 100; }
  .North, .South { left: 8px; right: 8px; height: 4px; cursor: ns-resize; }
  .East, .West { top: 8px; bottom: 8px; width: 4px; cursor: ew-resize; }
  .North { top: 0; }
  .South { bottom: 0; }
  .East { right: 0; }
  .West { left: 0; }
  .NorthEast, .NorthWest, .SouthEast, .SouthWest { width: 8px; height: 8px; }
  .NorthEast { top: 0; right: 0; cursor: nesw-resize; }
  .SouthWest { bottom: 0; left: 0; cursor: nesw-resize; }
  .NorthWest { top: 0; left: 0; cursor: nwse-resize; }
  .SouthEast { bottom: 0; right: 0; cursor: nwse-resize; }
</style>
