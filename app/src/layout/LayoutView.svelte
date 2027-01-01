<script>
  // Panels are positioned absolutely from the tree's rects and keyed by id, so splitting or
  // swapping never remounts a panel (terminals keep their canvas and attachment).
  import { onDestroy } from "svelte";
  import { clampBox, docked, panels as listPanels, rects, setRatio } from "@/layout/model.js";
  import { t } from "@/lib/i18n.js";

  // Floating panels stay in the tree (so every lookup still finds them) and `floats` holds their
  // box; the tiled layout is computed from the tree without them.
  let { tree, focus, hasKeyboard = true, zoom = false, floats = {}, onRatio = () => {}, onFloatBox = () => {}, onMovePanel = () => {}, panel } = $props();

  let host;
  let dropZone = $state(null);
  let dragPanel = $state(null);
  let cancelDrag = null;

  onDestroy(() => cancelDrag?.());

  const DRAG_THRESHOLD_PX = 6;
  const EDGE = 0.3;

  function dropLabel(side) {
    if (side === "left") return t("Dividir a la izquierda");
    if (side === "right") return t("Dividir a la derecha");
    if (side === "top") return t("Dividir arriba");
    if (side === "bottom") return t("Dividir abajo");
    return t("Intercambiar");
  }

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
    // Each card is inset by half a gap, so neighbours end up one gap apart (.docs/design.md).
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

  /** Which half of `box` a drop on `side` fills; "center" swaps, so it highlights the whole box. */
  function zoneOf(box, side) {
    if (side === "left") return { ...box, w: box.w / 2 };
    if (side === "right") return { ...box, x: box.x + box.w / 2, w: box.w / 2 };
    if (side === "top") return { ...box, h: box.h / 2 };
    if (side === "bottom") return { ...box, y: box.y + box.h / 2, h: box.h / 2 };
    return box;
  }

  /** Drop target under the pointer: a docked panel (and the side), a tab, the new-tab button or a space. */
  function dropTarget(ev, id) {
    const el = document.elementFromPoint(ev.clientX, ev.clientY)?.closest?.("[data-drop-tab], [data-drop-newtab], [data-drop-space], [data-drop-pinned]");
    // The place this layout is in: here the panel under the pointer counts.
    if (el?.contains(host)) return panelTarget(ev, id);
    if (el && "dropPinned" in el.dataset) return { kind: "pinned", el };
    if (el?.dataset.dropTab) return { kind: "tab", tabId: el.dataset.dropTab, el };
    if (el && "dropNewtab" in el.dataset) return { kind: "newTab", spaceId: el.dataset.dropNewtab || null, el };
    if (el?.dataset.dropSpace) return { kind: "space", spaceId: el.dataset.dropSpace, el };
    return panelTarget(ev, id);
  }

  function panelTarget(ev, id) {
    const rect = host.getBoundingClientRect();
    const px = (ev.clientX - rect.left) / rect.width;
    const py = (ev.clientY - rect.top) / rect.height;
    for (const [panelId, box] of boxes) {
      if (panelId === id || panelId in live || px < box.x || px > box.x + box.w || py < box.y || py > box.y + box.h) continue;
      const rx = (px - box.x) / box.w;
      const ry = (py - box.y) / box.h;
      const edges = [["left", rx], ["right", 1 - rx], ["top", ry], ["bottom", 1 - ry]].sort((a, b) => a[1] - b[1]);
      const side = edges[0][1] < EDGE ? edges[0][0] : "center";
      return { kind: "panel", panelId, side, zone: zoneOf(box, side) };
    }
    return null;
  }

  /**
   * Drags a docked panel by its header: onto another panel (a side splits, the middle swaps), a
   * tab, the "+" button or a space in the sidebar. A short move is still a plain click.
   */
  function startPanelDrag(e, id) {
    if (e.button !== 0 || zoom) return;
    const header = e.target.closest?.("header");
    if (!header || e.target.closest("button, input, select, textarea, a, [contenteditable='true']")) return;
    const label = (header.querySelector(".title, .path, .name, .label")?.textContent || header.textContent || "").trim().slice(0, 48) || t("Panel");
    const x0 = e.clientX;
    const y0 = e.clientY;
    let dragging = false;
    let target = null;
    let marked = null;
    const mark = (el) => {
      if (marked === el) return;
      marked?.classList.remove("drop-target");
      marked = el;
      marked?.classList.add("drop-target");
    };
    const move = (ev) => {
      if (!dragging) {
        if (Math.hypot(ev.clientX - x0, ev.clientY - y0) < DRAG_THRESHOLD_PX) return;
        dragging = true;
        document.body.classList.add("dragging-panel");
      }
      ev.preventDefault();
      dragPanel = { id, label, x: ev.clientX + 12, y: ev.clientY + 12 };
      target = dropTarget(ev, id);
      mark(target?.el ?? null);
      dropZone = target?.zone ? { ...target.zone, side: target.side } : null;
    };
    const finish = (commit) => {
      cancelDrag = null;
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", onUp);
      window.removeEventListener("blur", onBlur);
      window.removeEventListener("keydown", onKey);
      document.body.classList.remove("dragging-panel");
      mark(null);
      dragPanel = null;
      dropZone = null;
      if (!commit || !dragging || !target) return;
      const { el: _, zone: __, ...where } = target;
      onMovePanel(id, where);
    };
    const onUp = () => finish(true);
    const onBlur = () => finish(false);
    const onKey = (ev) => { if (ev.key === "Escape") { ev.preventDefault(); finish(false); } };
    cancelDrag = () => finish(false);
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", onUp);
    window.addEventListener("blur", onBlur);
    window.addEventListener("keydown", onKey);
  }

  /** Pixel rect of a panel, used to auto-tile along its longest side. */
  export function panelRect(id) {
    const box = boxes.get(id);
    if (!box || !host) return { w: 1, h: 1 };
    return { w: box.w * host.clientWidth, h: box.h * host.clientHeight };
  }

  /** The top right corner of a panel in the window, where its menus open. */
  export function panelCorner(id) {
    const box = boxes.get(id);
    if (!box || !host) return null;
    const rect = host.getBoundingClientRect();
    return { right: rect.left + (box.x + box.w) * rect.width, top: rect.top + box.y * rect.height };
  }
</script>

<div class="layout" bind:this={host}>
  {#each visible as p (p.id)}
    {@const floating = isFloating(p.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="slot" class:focused={hasKeyboard && p.id === focus} class:floating class:dragging={dragPanel?.id === p.id} style={panelStyle(boxes.get(p.id), floating)} onmousedowncapture={floating ? (e) => startFloat(e, p.id, "move") : (e) => startPanelDrag(e, p.id)}>
      {@render panel(p)}
      {#if floating}<div class="grip" title={t("Redimensionar")} onmousedown={(e) => { e.stopPropagation(); startFloat(e, p.id, "resize"); }}></div>{/if}
    </div>
  {/each}
  {#if dropZone}
    <div class="drop-zone" style={panelStyle(dropZone)}>
      <span class="drop-pill">{dropLabel(dropZone.side)}</span>
    </div>
  {/if}
  {#if dragPanel}
    <div class="drag-ghost" style="transform:translate3d({dragPanel.x}px,{dragPanel.y}px,0)">
      <span class="ghost-label">{dragPanel.label}</span>
    </div>
  {/if}
  {#each dividers as d (d.id)}
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="divider {d.dir}" style={dividerStyle(d)} onmousedown={(e) => startDrag(e, d)}></div>
  {/each}
</div>

<style>
  .layout { position: relative; width: 100%; height: 100%; overflow: hidden; }
  .slot { position: absolute; padding: 0; overflow: hidden; background: var(--term-bg); border: 1px solid var(--line); border-radius: var(--radius-card); transition: border-color var(--ease), opacity var(--ease), transform var(--ease); }
  .slot.focused { border-color: var(--line-focus); }
  .slot.dragging { opacity: 0.42; border-style: dashed; border-color: var(--accent); transform: scale(0.99); }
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
  .slot:not(.floating) :global(header) { cursor: grab; }
  :global(body.dragging-panel), :global(body.dragging-panel *) { cursor: grabbing !important; user-select: none; }
  .drop-zone { position: absolute; z-index: 30; pointer-events: none; display: grid; place-items: center; border: 2px solid var(--accent); border-radius: var(--radius-card); background: color-mix(in srgb, var(--accent) 18%, transparent); box-shadow: inset 0 0 0 1px color-mix(in srgb, var(--accent) 35%, transparent); transition: left var(--ease), top var(--ease), width var(--ease), height var(--ease); }
  .drop-pill { padding: 4px 10px; border-radius: var(--radius-ctl); background: var(--bg-raised); border: 1px solid var(--accent); color: var(--fg); font-size: 11px; font-weight: 600; box-shadow: var(--shadow-pop); }
  .grip { position: absolute; right: 0; bottom: 0; width: 14px; height: 14px; z-index: 5; cursor: nwse-resize; background: linear-gradient(135deg, transparent 50%, var(--line-focus) 50%, var(--line-focus) 60%, transparent 60%, transparent 72%, var(--line-focus) 72%, var(--line-focus) 82%, transparent 82%); }
</style>
