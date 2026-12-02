<script>
  // Tiles pets walk on (.docs/domain-model.md §6): drawn on one canvas below the pets and redrawn
  // only when the world, the tilesets or the size change. In build mode an overlay above the pets
  // paints with the pencil (left button) and erases with the eraser or the right button, both with a
  // square brush of 1–5 cells; the selection tool marks a zone and drags it somewhere else.
  import { BRUSH_SIZES, buildKeyAction, cycleTile, escapeAction, TOOL_KEYS } from "@/pets/keys.js";
  import { onDestroy, onMount } from "svelte";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { brushCells, cellAt, cells, erase, extractStructure, GRID, inRect, lineCells, moveRegion, normRect, paint, rectCells, stampOrigin, stampStructure, tileAt, tileLook } from "@/pets/world.js";

  /** tilesets: parseTileset results; world: world.js; building: build mode on; paused: a dialog owns the keyboard. */
  /** platforms: world.js tileFloors, outlined in build mode so it is clear where pets can walk. */
  /** onEdit: called once before each stroke or zone move, so App can record it for undo. */
  /** structures: prebuilt (plugins) and saved (`user: true`) ones, stamped with the stamp tool. */
  let {
    tilesets, world, platforms = [], scale = 1, structures = [], building, paused = false, canUndo = false, canRedo = false,
    onPaint, onEdit = () => {}, onUndo = () => {}, onRedo = () => {}, onExit, onClear, onSaveStructure = () => {}, onDeleteStructure = () => {},
  } = $props();

  const PREVIEW = 20;
  let host = $state();
  let canvas = $state();
  let tool = $state("pencil");
  let selected = $state(null);
  let hover = $state(null);
  let size = $state(1);
  /** The selected zone (normRect) and, while dragging it, the offset in cells. */
  let selection = $state(null);
  let offset = $state(null);
  /** The structure the stamp tool places, the structures menu, and the name being typed for a new one. */
  let stamp = $state.raw(null);
  let menuOpen = $state(false);
  let naming = $state(null);
  let ghost = $state();
  let sheets = $state.raw({});
  const atlases = {};
  let stroke = null;
  let resizeObserver;

  const tileMap = $derived(new Map(tilesets.flatMap((set) => set.tiles.map((tile) => [tile.kind, { ...tile, set }]))));
  const palette = $derived(tilesets.flatMap((set) => set.tiles.map((tile) => ({ ...tile, set }))));
  const roleOf = (tile) => (tile.food ? "food" : tile.liquid ? "water" : tile.rest ? "rest" : tile.solid ? "solid" : "decor");
  const groups = $derived(
    [
      { role: "solid", label: t("Plataformas"), hint: t("Sólidas: las mascotas caminan sobre su borde de arriba") },
      { role: "decor", label: t("Decoración"), hint: t("No son sólidas: las mascotas las atraviesan") },
      { role: "water", label: t("Agua"), hint: t("Las que nadan se meten; las demás la evitan y, si caen, nadan a la orilla") },
      { role: "rest", label: t("Descanso"), hint: t("Las mascotas van a acurrucarse encima") },
      { role: "food", label: t("Comida"), hint: t("Las mascotas van a comerla y desaparece") },
    ]
      .map((g) => ({ ...g, tiles: palette.filter((tile) => roleOf(tile) === g.role) }))
      .filter((g) => g.tiles.length),
  );

  /** Drawn size of a cell: GRID, times pets.size. */
  const cellPx = $derived(GRID * scale);

  $effect(() => {
    if (!selected && palette.length) selected = palette[0].kind;
  });

  /** Rasterizes each sheet once at the drawn size (crisp SVG at any DPR), then slices it. */
  function atlasFor(set, dpr) {
    const k = (cellPx / set.size) * dpr;
    const id = `${set.url}@${k}`;
    if (atlases[id]) return atlases[id].ready ? atlases[id] : null;
    const entry = (atlases[id] = { ready: false, k, canvas: document.createElement("canvas") });
    const img = new Image();
    img.onload = () => {
      entry.canvas.width = Math.ceil(img.naturalWidth * k);
      entry.canvas.height = Math.ceil(img.naturalHeight * k);
      entry.canvas.getContext("2d").drawImage(img, 0, 0, entry.canvas.width, entry.canvas.height);
      entry.ready = true;
      if (!sheets[set.url]) sheets = { ...sheets, [set.url]: { w: img.naturalWidth, h: img.naturalHeight } };
      redraw();
    };
    img.src = set.url;
    return null;
  }

  /** Draws tiles `[[col, row, kind]]` on a canvas, `size` px per cell (the board and the stamp preview). */
  function drawTiles(ctx, list, size, dpr) {
    for (const [c, r, kind] of list) {
      const tile = tileMap.get(kind);
      if (!tile) continue;
      const atlas = atlasFor(tile.set, dpr);
      if (!atlas) continue;
      const src = tile.set.size * atlas.k;
      ctx.drawImage(atlas.canvas, tile.col * src, tile.row * src, src, src, c * size, r * size, size, size);
    }
  }

  function drawGhost() {
    if (!ghost || !stamp) return;
    const dpr = window.devicePixelRatio || 1;
    ghost.width = Math.round(stamp.w * cellPx * dpr);
    ghost.height = Math.round(stamp.h * cellPx * dpr);
    // Drawn as it will look once placed (grass under a block turns into dirt, water under water is deep).
    const placed = { tiles: new Map(stamp.tiles.map(([c, r, kind]) => [`${c},${r}`, kind])) };
    drawTiles(ghost.getContext("2d"), stamp.tiles.map(([c, r]) => [c, r, tileLook(placed, c, r, tileMap)]), cellPx * dpr, dpr);
  }

  $effect(() => {
    stamp;
    ghost;
    sheets;
    drawGhost();
  });

  function redraw() {
    if (!canvas || !host) return;
    const dpr = window.devicePixelRatio || 1;
    const w = host.clientWidth;
    const h = host.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext("2d");
    ctx.clearRect(0, 0, canvas.width, canvas.height);
    const visible = cells(world).filter(({ c, r }) => c * cellPx < w && r * cellPx < h);
    drawTiles(ctx, visible.map(({ c, r }) => [c, r, tileLook(world, c, r, tileMap)]), cellPx * dpr, dpr);
  }

  $effect(() => {
    world;
    tileMap;
    redraw();
  });

  function pointIn(e) {
    const origin = host.getBoundingClientRect();
    return cellAt((e.clientX - origin.left) / scale, (e.clientY - origin.top) / scale);
  }

  function apply(list) {
    const erasing = stroke?.erase;
    if (!erasing && !selected) return;
    // A brush at the window's edge would also paint cells off the window, which nobody can see.
    const cols = Math.ceil(host.clientWidth / cellPx);
    const rows = Math.ceil(host.clientHeight / cellPx);
    const area = list.flatMap((cell) => brushCells(cell, size)).filter(({ c, r }) => c < cols && r < rows);
    onPaint(erasing ? erase(world, area) : paint(world, area, selected));
  }

  function onDown(e) {
    if (e.button !== 0 && e.button !== 2) return;
    e.preventDefault();
    const cell = pointIn(e);
    menuOpen = false;
    if (tool === "stamp") {
      if (e.button === 2) return pickTool("pencil");
      onEdit();
      onPaint(stampStructure(world, stamp, cell));
      return;
    }
    e.currentTarget.setPointerCapture(e.pointerId);
    if (tool === "select" && e.button === 0) {
      // Inside the selection: drag it (starting from the world as it is now); outside: select anew.
      stroke = selection && inRect(selection, cell) ? { move: cell, from: world } : { select: cell };
      if (stroke.select) selection = normRect(cell, cell);
      else onEdit();
      return;
    }
    stroke = { last: cell, erase: e.button === 2 || tool === "eraser" };
    onEdit();
    apply([cell]);
  }

  function onMove(e) {
    const cell = pointIn(e);
    hover = cell;
    if (!stroke) return;
    if (stroke.select) return (selection = normRect(stroke.select, cell));
    if (stroke.move) {
      const dc = Math.max(cell.c - stroke.move.c, -selection.c1);
      const dr = Math.max(cell.r - stroke.move.r, -selection.r1);
      if (offset?.dc === dc && offset?.dr === dr) return;
      offset = { dc, dr };
      onPaint(moveRegion(stroke.from, selection, dc, dr));
      return;
    }
    if (cell.c === stroke.last.c && cell.r === stroke.last.r) return;
    apply(lineCells(stroke.last, cell));
    stroke.last = cell;
  }

  function onUp() {
    if (stroke?.move && offset) {
      const { dc, dr } = offset;
      selection = { c1: selection.c1 + dc, r1: selection.r1 + dr, c2: selection.c2 + dc, r2: selection.r2 + dr };
    }
    stroke = null;
    offset = null;
  }

  function pickTool(next) {
    tool = next;
    if (next !== "select") selection = null;
    if (next !== "stamp") stamp = null;
    naming = null;
  }

  function useStructure(structure) {
    pickTool("stamp");
    stamp = structure;
    menuOpen = false;
  }

  const selected_structure = $derived(selection ? extractStructure(world, selection) : null);

  function saveStructure() {
    const name = naming?.trim();
    if (!name || !selected_structure) return;
    onSaveStructure(name, selected_structure);
    naming = null;
  }

  function onKey(e) {
    if (!building || paused) return;
    // Physical key (KeyZ / KeyY), so it works on any keyboard layout.
    if ((e.ctrlKey || e.metaKey) && (e.code === "KeyZ" || e.code === "KeyY")) {
      e.preventDefault();
      e.stopPropagation();
      if (stroke) return;
      selection = null;
      if (e.code === "KeyY" || e.shiftKey) onRedo();
      else onUndo();
      return;
    }
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      const action = escapeAction({ menuOpen, naming });
      if (action === "menu") menuOpen = false;
      else if (action === "naming") naming = null;
      else onExit();
    } else if ((e.key === "Delete" || e.key === "Backspace") && selection && naming === null) {
      e.preventDefault();
      e.stopPropagation();
      onEdit();
      onPaint(erase(world, rectCells(selection)));
    } else {
      runKey(e);
    }
  }

  /** Builder shortcuts (keys.js): tools, brush size, palette cycling, structures menu, eyedropper. */
  function runKey(e) {
    // Build mode owns the keyboard, as Esc and Delete do: the focused terminal or editor must not get these letters.
    if (stroke) return;
    const action = buildKeyAction(e, { naming });
    if (!action) return;
    e.preventDefault();
    e.stopPropagation();
    if (action.type === "tool") pickTool(action.tool);
    else if (action.type === "size") size = action.size;
    else if (action.type === "structures") menuOpen = !menuOpen;
    else if (action.type === "cycle") {
      selected = cycleTile(groups.flatMap((g) => g.tiles).map((tile) => tile.kind), selected, action.delta);
      if (tool !== "pencil") pickTool("pencil");
    } else if (action.type === "eyedropper" && hover) {
      const kind = tileAt(world, hover);
      if (kind && tileMap.has(kind)) {
        selected = kind;
        pickTool("pencil");
      }
    }
  }

  $effect(() => {
    if (!building) {
      selection = null;
      stroke = null;
      stamp = null;
      menuOpen = false;
      naming = null;
    }
  });

  const brushOrigin = (cell) => brushCells({ c: cell.c, r: cell.r }, size)[0] ?? cell;
  const zoneStyle = (rect, d = { dc: 0, dr: 0 }) =>
    `left:${(rect.c1 + d.dc) * cellPx}px;top:${(rect.r1 + d.dr) * cellPx}px;width:${(rect.c2 - rect.c1 + 1) * cellPx}px;height:${(rect.r2 - rect.r1 + 1) * cellPx}px`;

  function previewStyle(tile) {
    const sheet = sheets[tile.set.url];
    if (!sheet) return "";
    const k = PREVIEW / tile.set.size;
    return `background-image:url("${tile.set.url}");background-size:${sheet.w * k}px ${sheet.h * k}px;background-position:${-tile.col * PREVIEW}px ${-tile.row * PREVIEW}px`;
  }

  onMount(() => {
    resizeObserver = new ResizeObserver(redraw);
    resizeObserver.observe(host);
    window.addEventListener("keydown", onKey, true);
    // Load every sheet up front so the toolbar previews have their sizes.
    for (const set of tilesets) atlasFor(set, window.devicePixelRatio || 1);
  });

  onDestroy(() => {
    resizeObserver?.disconnect();
    window.removeEventListener("keydown", onKey, true);
  });
</script>

<div class="tiles" bind:this={host}><canvas bind:this={canvas}></canvas></div>

{#if building}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div
    class="build"
    style="--grid:{cellPx}px"
    onpointerdown={onDown}
    onpointermove={onMove}
    onpointerup={onUp}
    onpointercancel={onUp}
    onpointerleave={() => (hover = null)}
    oncontextmenu={(e) => e.preventDefault()}
  >
    {#each platforms as f (`${f.y},${f.x1}`)}
      <div class="walk" style="left:{f.x1}px;top:{f.y - 1}px;width:{f.x2 - f.x1}px"></div>
    {/each}
    {#if selection}
      <div class="zone" class:moving={!!offset} style={zoneStyle(selection, offset ?? undefined)}></div>
    {/if}
    {#if hover && stamp}
      {@const o = stampOrigin(stamp, hover)}
      <canvas class="ghost" bind:this={ghost} style="left:{o.c * cellPx}px;top:{o.r * cellPx}px;width:{stamp.w * cellPx}px;height:{stamp.h * cellPx}px"></canvas>
    {/if}
    {#if hover && tool !== "select" && tool !== "stamp"}
      {@const at = brushOrigin(hover)}
      <div class="cursor" class:erasing={tool === "eraser"} style="left:{at.c * cellPx}px;top:{at.r * cellPx}px;width:{size * cellPx}px;height:{size * cellPx}px"></div>
    {/if}
  </div>
  <div class="toolbar" role="toolbar" aria-label={t("Construir para las mascotas")} title={t("Atajos: B lápiz, E goma, S selección, T estructuras, I tomar el tile, 1–4 pincel, [ ] tile anterior o siguiente")}>
    <button class:active={tool === "pencil"} title={t("Lápiz (clic o arrastrar) — {key}", { key: TOOL_KEYS.pencil })} onclick={() => pickTool("pencil")}><Icon name="pencil" /></button>
    <button class:active={tool === "eraser"} title={t("Goma (también con clic derecho) — {key}", { key: TOOL_KEYS.eraser })} onclick={() => pickTool("eraser")}><Icon name="eraser" /></button>
    <button class:active={tool === "select"} title={t("Seleccionar una zona y arrastrarla para moverla (Supr la borra) — {key}", { key: TOOL_KEYS.select })} onclick={() => pickTool("select")}><Icon name="select" /></button>
    <span class="menu-anchor">
      <button class:active={tool === "stamp" || menuOpen} title={t("Estructuras: colocar una ya hecha o guardar la selección — {key}", { key: TOOL_KEYS.structures })} onclick={() => (menuOpen = !menuOpen)}><Icon name="blocks" /></button>
      {#if menuOpen}
        <div class="structures" role="menu">
          {#if selected_structure}
            <button class="save" onclick={() => { naming = ""; menuOpen = false; }}><Icon name="save" size={14} />{t("Guardar la selección como estructura")}</button>
          {:else}
            <p class="hint">{t("Selecciona una zona para guardarla como estructura.")}</p>
          {/if}
          {#each structures as s (s.id)}
            <div class="row" class:current={stamp?.id === s.id}>
              <button class="name" onclick={() => useStructure(s)}>{s.name}<span class="dim">{s.w}×{s.h}</span></button>
              {#if s.user}
                <button class="del" title={t("Borrar la estructura «{name}»", { name: s.name })} onclick={() => onDeleteStructure(s)}><Icon name="trash" size={14} /></button>
              {/if}
            </div>
          {:else}
            <p class="hint">{t("No hay estructuras.")}</p>
          {/each}
        </div>
      {/if}
    </span>
    {#if naming !== null}
      <!-- svelte-ignore a11y_autofocus -->
      <input
        class="naming"
        placeholder={t("Nombre de la estructura")}
        maxlength="40"
        autofocus
        bind:value={naming}
        onkeydown={(e) => { e.stopPropagation(); if (e.key === "Enter") saveStructure(); else if (e.key === "Escape") naming = null; }}
      />
      <button title={t("Guardar")} disabled={!naming.trim()} onclick={saveStructure}><Icon name="save" /></button>
    {/if}
    <span class="sep"></span>
    {#each BRUSH_SIZES as n, i (n)}
      <button class="size" class:active={size === n} disabled={tool === "select"} title={t("Tamaño del pincel: {n}×{n} — {key}", { n, key: i + 1 })} onclick={() => (size = n)}>
        <span class="dot" style="width:{4 + n * 2}px;height:{4 + n * 2}px"></span>
      </button>
    {/each}
    <span class="sep"></span>
    {#each groups as group (group.role)}
      <span class="group {group.role}" title={group.hint}>{group.label}</span>
      {#each group.tiles as tile (tile.kind)}
        <button
          class="tile {group.role}"
          class:active={tool === "pencil" && selected === tile.kind}
          title="{tile.name} — {group.hint}"
          onclick={() => { selected = tile.kind; pickTool("pencil"); }}
        ><span class="preview" style={previewStyle(tile)}></span></button>
      {/each}
    {/each}
    <span class="sep"></span>
    <button disabled={!canUndo} title={t("Deshacer (Ctrl+Z)")} onclick={() => { selection = null; onUndo(); }}><Icon name="undo" /></button>
    <button disabled={!canRedo} title={t("Rehacer (Ctrl+Shift+Z)")} onclick={() => { selection = null; onRedo(); }}><Icon name="redo" /></button>
    <button class="danger" title={t("Borrar todas las construcciones")} onclick={onClear}><Icon name="trash" /></button>
    <button title={t("Salir del modo construcción (Esc)")} onclick={onExit}><Icon name="close" /></button>
  </div>
{/if}

<style>
  /* Tiles sit below the pets (25); the build overlay and toolbar above them. */
  .tiles { position: absolute; inset: 0; pointer-events: none; overflow: hidden; z-index: 24; }
  .tiles canvas { width: 100%; height: 100%; display: block; }
  .build {
    position: absolute; inset: 0; z-index: 26; cursor: crosshair; touch-action: none;
    background-image: linear-gradient(to right, var(--line) 1px, transparent 1px), linear-gradient(to bottom, var(--line) 1px, transparent 1px);
    background-size: var(--grid) var(--grid);
  }
  .cursor { position: absolute; box-sizing: border-box; border: 1px solid var(--accent); border-radius: 2px; background: color-mix(in srgb, var(--accent) 18%, transparent); pointer-events: none; }
  /* The walkable top edge of every platform. */
  .walk { position: absolute; height: 2px; border-radius: 1px; background: var(--success); box-shadow: 0 0 0 1px color-mix(in srgb, var(--success) 35%, transparent); pointer-events: none; }
  .group { margin: 0 2px 0 6px; font-size: 10px; color: var(--fg-faint); text-transform: uppercase; letter-spacing: .04em; cursor: help; }
  .group:first-of-type { margin-left: 2px; }
  /* A green underline marks solid tiles; decorations get a dashed one. */
  .toolbar button.tile { position: relative; }
  .toolbar button.tile.solid::after, .toolbar button.tile.decor::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: 2px; height: 2px; border-radius: 1px; }
  .toolbar button.tile.solid::after { background: var(--success); }
  .toolbar button.tile.decor::after { border-top: 2px dashed var(--fg-faint); height: 0; }
  /* Water gets a wavy (dotted accent) underline; resting tiles a muted solid one. */
  .toolbar button.tile.water::after, .toolbar button.tile.rest::after { content: ""; position: absolute; left: 6px; right: 6px; bottom: 2px; height: 0; }
  .toolbar button.tile.water::after { border-top: 2px dotted var(--accent); }
  .toolbar button.tile.rest::after { border-top: 2px solid var(--fg-muted); }
  .ghost { position: absolute; opacity: .6; pointer-events: none; outline: 1px dashed var(--accent); }
  .menu-anchor { position: relative; display: flex; }
  .structures {
    position: absolute; top: calc(100% + 6px); left: 0; z-index: 28; width: max-content; min-width: 240px; max-width: 320px; max-height: 320px; overflow: auto; padding: 4px;
    background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop);
  }
  .structures .row { display: flex; align-items: center; }
  .structures .row.current .name { color: var(--fg); background: var(--bg-selected); }
  .toolbar .structures button.name, .toolbar .structures button.save { flex: 1; width: auto; height: auto; min-height: 28px; justify-content: space-between; display: flex; align-items: center; gap: 8px; padding: 4px 8px; font: inherit; line-height: 1.3; text-align: left; }
  .toolbar .structures button.save { justify-content: flex-start; color: var(--accent-text); }
  .toolbar .structures button.del { width: 28px; height: 28px; }
  .toolbar .structures button.del:hover { color: var(--danger); }
  .structures .dim { color: var(--fg-faint); font-size: 11px; }
  .structures .hint { margin: 4px 8px; color: var(--fg-faint); font-size: 11px; }
  .naming { height: 26px; width: 160px; padding: 0 8px; border: 1px solid var(--line-focus); border-radius: var(--radius-ctl); background: var(--bg-input); color: var(--fg); font: inherit; }
  .zone { position: absolute; box-sizing: border-box; border: 1px dashed var(--accent); background: color-mix(in srgb, var(--accent) 10%, transparent); cursor: move; pointer-events: none; }
  .zone.moving { border-style: solid; }
  .toolbar button:disabled { opacity: .4; cursor: default; background: none; }
  .dot { display: block; border-radius: 2px; background: currentColor; }
  .cursor.erasing { border-color: var(--danger); background: color-mix(in srgb, var(--danger) 18%, transparent); }
  .toolbar {
    /* Centered with auto margins (not left: 50%) so it can use the full width before wrapping. */
    position: absolute; top: 10px; left: 12px; right: 12px; width: fit-content; margin: 0 auto; z-index: 27; display: flex; align-items: center; gap: 2px; flex-wrap: wrap; justify-content: center;
    padding: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); box-shadow: var(--shadow-pop);
  }
  .toolbar button { display: grid; place-items: center; width: 30px; height: 30px; padding: 0; border: 0; border-radius: var(--radius-ctl); background: none; color: var(--fg-muted); cursor: pointer; transition: background var(--ease), color var(--ease); }
  .toolbar button:hover { background: var(--bg-hover); color: var(--fg); }
  .toolbar button.active { background: var(--bg-selected); color: var(--fg); box-shadow: inset 0 0 0 1px var(--accent); }
  .toolbar button.danger:hover { color: var(--danger); }
  .preview { width: 20px; height: 20px; background-repeat: no-repeat; }
  .sep { width: 1px; height: 20px; margin: 0 4px; background: var(--line); }
</style>
