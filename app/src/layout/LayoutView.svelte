<script>
  // Panels are positioned absolutely from the tree's rects and keyed by id, so splitting or
  // swapping never remounts a panel (terminals keep their canvas and attachment).
  import { clampBox, docked, panels as listPanels, rects, setRatio } from "./model.js";
  import { t } from "../lib/i18n.js";

  // Floating panels stay in the tree (so every lookup still finds them) and `floats` holds their
  // box; the tiled layout is computed from the tree without them.
  let { tree, focus, zoom = false, floats = {}, onRatio = () => {}, onFloatBox = () => {}, panel } = $props();

  let host;

  // One derivation from the tree keeps panels, rects and dividers consistent with each other.
  const geometry = $derived.by(() => {
    const current = tree;
    if (zoom) return { visible: listPanels(current).filter((p) => p.id === focus), boxes: new Map([[focus, { x: 0, y: 0, w: 1, h: 1 }]]), dividers: [] };
    const all = listPanels(current);
    const live = Object.fromEntries(Object.entries(floats ?? {}).filter(([id]) => all.some((p) => p.id === id)));
    const base = docked(current, live);
    const boxes = base ? rects(base) : new Map();
    for (const [id, box] of Object.entries(live)) boxes.set(id, box);
    return { visible: all, boxes, dividers: base ? collectDividers(base) : [], live };
  });
  const visible = $derived(geometry.visible);
  const boxes = $derived(geometry.boxes);
  const dividers = $derived(geometry.dividers);
  const live = $derived(geometry.live ?? {});
  const isFloating = (id) => !zoom && id in live;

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


  function panelStyle(box, floating = false) {
    // A keyed panel being removed can re-render once against the new tree.
    if (!box) return "display:none";
    if (floating) return `left:${pct(box.x)};top:${pct(box.y)};width:${pct(box.w)};height:${pct(box.h)}`;
    // Each card is inset by half a gap, so neighbours end up one gap apart (SPEC §2.12).
    return `left:calc(${pct(box.x)} + var(--gap) / 2);top:calc(${pct(box.y)} + var(--gap) / 2);width:calc(${pct(box.w)} - var(--gap));height:calc(${pct(box.h)} - var(--gap))`;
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

  /** Drags a floating panel by its header, or resizes it from the corner grip. */
  function startFloat(e, id, mode) {
    if (e.button !== 0) return;
    if (mode === "move") {
      const header = e.target.closest?.("header");
      if (!header || e.target.closest("button, input, select, textarea, a, [contenteditable='true']")) return;
    }
    e.preventDefault();
    const rect = host.getBoundingClientRect();
    const start = { ...live[id] };
    const x0 = e.clientX;
    const y0 = e.clientY;
    const move = (ev) => {
      const dx = (ev.clientX - x0) / rect.width;
      const dy = (ev.clientY - y0) / rect.height;
      onFloatBox(id, clampBox(mode === "move" ? { ...start, x: start.x + dx, y: start.y + dy } : { ...start, w: start.w + dx, h: start.h + dy }));
    };
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
      document.body.classList.remove("dragging-float");
    };
    document.body.classList.add("dragging-float");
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
    {@const floating = isFloating(p.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="slot" class:focused={p.id === focus} class:floating style={panelStyle(boxes.get(p.id), floating)} onmousedowncapture={floating ? (e) => startFloat(e, p.id, "move") : null}>
      {@render panel(p)}
      {#if floating}<div class="grip" title={t("Redimensionar")} onmousedown={(e) => { e.stopPropagation(); startFloat(e, p.id, "resize"); }}></div>{/if}
    </div>
  {/each}
  {#each dividers as d (d.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="divider {d.dir}" style={dividerStyle(d)} onmousedown={(e) => startDrag(e, d)}></div>
  {/each}
</div>

<style>
  .layout { position: relative; width: 100%; height: 100%; overflow: hidden; }
  .slot { position: absolute; padding: 0; overflow: hidden; background: var(--term-bg); border: 1px solid var(--line); border-radius: var(--radius-card); transition: border-color var(--ease); }
  .slot.focused { border-color: var(--line-focus); }
  .divider { position: absolute; z-index: 2; border-radius: 3px; transition: background var(--ease); }
  .divider.row { width: var(--gap); margin-left: calc(var(--gap) / -2); cursor: col-resize; }
  .divider.column { height: var(--gap); margin-top: calc(var(--gap) / -2); cursor: row-resize; }
  .divider:hover { background: color-mix(in srgb, var(--accent) 35%, transparent); }
  :global(body.dragging-row) { cursor: col-resize; }
  :global(body.dragging-column) { cursor: row-resize; }
  :global(body.dragging-row .slot), :global(body.dragging-column .slot), :global(body.dragging-float .slot) { pointer-events: none; }
  :global(body.dragging-float) { cursor: grabbing; user-select: none; }
  .slot.floating { z-index: 20; box-shadow: var(--shadow-pop); }
  .slot.floating.focused { z-index: 21; }
  .slot.floating :global(header) { cursor: grab; }
  .grip { position: absolute; right: 0; bottom: 0; width: 14px; height: 14px; z-index: 5; cursor: nwse-resize; background: linear-gradient(135deg, transparent 50%, var(--line-focus) 50%, var(--line-focus) 60%, transparent 60%, transparent 72%, var(--line-focus) 72%, var(--line-focus) 82%, transparent 82%); }
</style>
