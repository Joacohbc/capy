<script>
  // Panels are positioned absolutely from the tree's rects and keyed by id, so splitting or
  // swapping never remounts a panel (terminals keep their canvas and attachment).
  import { panels as listPanels, rects, setRatio } from "./model.js";

  let { tree, focus, zoom = false, onRatio = () => {}, panel } = $props();

  let host;

  // One derivation from the tree keeps panels, rects and dividers consistent with each other.
  const geometry = $derived.by(() => {
    const current = tree;
    if (zoom) return { visible: listPanels(current).filter((p) => p.id === focus), boxes: new Map([[focus, { x: 0, y: 0, w: 1, h: 1 }]]), dividers: [] };
    return { visible: listPanels(current), boxes: rects(current), dividers: collectDividers(current) };
  });
  const visible = $derived(geometry.visible);
  const boxes = $derived(geometry.boxes);
  const dividers = $derived(geometry.dividers);
  const multiple = $derived(visible.length > 1);

  function collectDividers(node, box = { x: 0, y: 0, w: 1, h: 1 }, out = []) {
    if (node.type === "panel") return out;
    if (node.dir === "row") {
      const w = box.w * node.ratio;
      out.push({ id: node.id, dir: "row", box, at: box.x + w });
      collectDividers(node.a, { ...box, w }, out);
      collectDividers(node.b, { ...box, x: box.x + w, w: box.w - w }, out);
    } else {
      const h = box.h * node.ratio;
      out.push({ id: node.id, dir: "column", box, at: box.y + h });
      collectDividers(node.a, { ...box, h }, out);
      collectDividers(node.b, { ...box, y: box.y + h, h: box.h - h }, out);
    }
    return out;
  }

  const pct = (v) => `${(v * 100).toFixed(4)}%`;


  function panelStyle(box) {
    // A keyed panel being removed can re-render once against the new tree.
    if (!box) return "display:none";
    return `left:${pct(box.x)};top:${pct(box.y)};width:${pct(box.w)};height:${pct(box.h)}`;
  }

  function dividerStyle(d) {
    return d.dir === "row"
      ? `left:${pct(d.at)};top:${pct(d.box.y)};height:${pct(d.box.h)}`
      : `top:${pct(d.at)};left:${pct(d.box.x)};width:${pct(d.box.w)}`;
  }

  function startDrag(e, d) {
    e.preventDefault();
    const rect = host.getBoundingClientRect();
    const move = (ev) => {
      const ratio = d.dir === "row"
        ? ((ev.clientX - rect.left) / rect.width - d.box.x) / d.box.w
        : ((ev.clientY - rect.top) / rect.height - d.box.y) / d.box.h;
      onRatio(setRatio(tree, d.id, ratio));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-row", "dragging-column");
    };
    document.body.classList.add(`dragging-${d.dir}`);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  }

  /** Pixel rect of a panel, used to auto-tile along its longest side. */
  export function panelRect(id) {
    const box = boxes.get(id);
    if (!box || !host) return { w: 1, h: 1 };
    return { w: box.w * host.clientWidth, h: box.h * host.clientHeight };
  }
</script>

<div class="layout" bind:this={host}>
  {#each visible as p (p.id)}
    <div class="slot" class:focused={multiple && p.id === focus} style={panelStyle(boxes.get(p.id))}>
      {@render panel(p)}
    </div>
  {/each}
  {#each dividers as d (d.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="divider {d.dir}" style={dividerStyle(d)} onmousedown={(e) => startDrag(e, d)}></div>
  {/each}
</div>

<style>
  .layout { position: relative; width: 100%; height: 100%; overflow: hidden; background: var(--border); }
  .slot { position: absolute; padding: 0; overflow: hidden; background: var(--term-bg); border: 0.5px solid var(--border); }
  .slot.focused::after { content: ""; position: absolute; left: 0; right: 0; top: 0; height: 2px; background: var(--accent); pointer-events: none; }
  .divider { position: absolute; z-index: 2; }
  .divider.row { width: 6px; margin-left: -3px; cursor: col-resize; }
  .divider.column { height: 6px; margin-top: -3px; cursor: row-resize; }
  .divider:hover { background: color-mix(in srgb, var(--accent) 50%, transparent); }
  :global(body.dragging-row) { cursor: col-resize; }
  :global(body.dragging-column) { cursor: row-resize; }
  :global(body.dragging-row .slot), :global(body.dragging-column .slot) { pointer-events: none; }
</style>
