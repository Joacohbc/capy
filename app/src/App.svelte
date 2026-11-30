<script>
  import { onDestroy, onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import { listen } from "@tauri-apps/api/event";
  import { getCurrentWindow } from "@tauri-apps/api/window";
  import TerminalPanel from "./terminal/TerminalPanel.svelte";
  import LayoutView from "./layout/LayoutView.svelte";
  import TabBar from "./layout/TabBar.svelte";
  import { CommandRegistry } from "./commands/registry.js";
  import { chordFromEvent, Keymap, parseKeysJson } from "./keymap/keymap.js";
  import { autoDir, findPanel, neighbor, panels, resize, swap } from "./layout/model.js";
  import * as W from "./layout/workspace.js";
  import { benchConfig, mark } from "./lib/bench.js";

  const SAVE_DEBOUNCE_MS = 400;
  const RESIZE_STEP = 0.05;
  const DIRECTIONS = ["left", "right", "up", "down"];

  let ws = $state(null);
  let home = "/";
  let titles = $state({});
  let resizeMode = $state(false);
  let passthrough = $state(false);
  let notice = $state("");
  let keymap = new Keymap();
  let layout = $state();
  let saveTimer;
  let mruCycling = false;
  let stopConfigWatch;

  const commands = new CommandRegistry();
  const space = $derived(ws && W.activeSpace(ws));
  const tab = $derived(ws && W.activeTab(ws));

  function setWs(next) {
    ws = next;
    clearTimeout(saveTimer);
    saveTimer = setTimeout(() => invoke("state_save", { name: "workspace", json: W.serialize(ws) }), SAVE_DEBOUNCE_MS);
  }

  const setTab = (fn) => setWs(W.updateTab(ws, fn));
  const killPanels = (tree) => {
    for (const p of panels(tree)) if (p.kind === "terminal" && p.state.sessionId != null) invoke("term_kill", { id: p.state.sessionId });
  };

  function patchPanelState(panelId, patch) {
    const owner = ws.spaces.flatMap((s) => s.tabs).find((t) => findPanel(t.tree, panelId));
    if (!owner) return;
    const walk = (n) => (n.type === "panel" ? (n.id === panelId ? { ...n, state: { ...n.state, ...patch } } : n) : { ...n, a: walk(n.a), b: walk(n.b) });
    setWs({ ...ws, spaces: ws.spaces.map((s) => ({ ...s, tabs: s.tabs.map((t) => (t.id === owner.id ? { ...t, tree: walk(t.tree) } : t)) })) });
  }

  async function focusedCwd() {
    const p = findPanel(tab.tree, tab.focus);
    if (p?.kind !== "terminal") return space.cwd;
    if (p.state.sessionId == null) return p.state.cwd ?? space.cwd;
    return (await invoke("term_cwd", { id: p.state.sessionId }).catch(() => null)) ?? p.state.cwd ?? space.cwd;
  }

  async function openTerminal(cwd) {
    setWs(W.splitFocused(ws, W.terminalPanel(cwd), autoDir(layout.panelRect(tab.focus))));
  }

  function closePanel(panelId) {
    const p = findPanel(tab.tree, panelId);
    if (p) killPanels(p);
    setWs(W.closePanel(ws, panelId).ws);
  }

  function closeTab(tabId) {
    const t = space.tabs.find((x) => x.id === tabId);
    if (t) killPanels(t.tree);
    setWs(W.closeTab(ws, tabId));
  }

  function registerCommands() {
    for (const dir of DIRECTIONS) {
      commands.register(`pane.focus.${dir}`, `Panel: enfocar ${dir}`, () => {
        const id = neighbor(tab.tree, tab.focus, dir);
        if (id) setTab((t) => ({ ...t, focus: id, zoom: false }));
      });
      commands.register(`pane.swap.${dir}`, `Panel: intercambiar ${dir}`, () => {
        const id = neighbor(tab.tree, tab.focus, dir);
        if (id) setTab((t) => ({ ...t, tree: swap(t.tree, t.focus, id) }));
      });
      commands.register(`pane.resize.${dir}`, `Panel: agrandar ${dir}`, () => setTab((t) => ({ ...t, tree: resize(t.tree, t.focus, dir, RESIZE_STEP) })));
    }
    commands.register("pane.newTerminal", "Panel: nueva terminal", () => openTerminal(space.cwd));
    commands.register("pane.duplicate", "Panel: duplicar", async () => openTerminal(await focusedCwd()));
    commands.register("pane.close", "Panel: cerrar", () => closePanel(tab.focus));
    commands.register("pane.zoom", "Panel: zoom", () => setTab((t) => ({ ...t, zoom: !t.zoom })));
    commands.register("pane.resizeMode", "Panel: modo resize", () => (resizeMode = true));
    commands.register("pane.resizeMode.exit", "Panel: salir del modo resize", () => (resizeMode = false));
    commands.register("tab.new", "Pestaña: nueva", () => setWs(W.addTab(ws, W.newTab(space.cwd))));
    commands.register("tab.close", "Pestaña: cerrar", () => closeTab(tab.id));
    commands.register("tab.reopen", "Pestaña: reabrir cerrada", () => setWs(W.reopenTab(ws)));
    commands.register("tab.mruNext", "Pestaña: siguiente reciente", () => { mruCycling = true; setWs(W.cycleMru(ws, 1)); });
    commands.register("tab.mruPrevious", "Pestaña: anterior reciente", () => { mruCycling = true; setWs(W.cycleMru(ws, -1)); });
    for (let n = 1; n <= 9; n++) commands.register(`tab.goto.${n}`, `Pestaña: ir a ${n}`, () => setWs(W.gotoTab(ws, n)));
    commands.register("space.new", "Espacio: nuevo", () => setWs(W.addSpace(ws, `space ${ws.spaces.length + 1}`, home)));
    commands.register("space.previous", "Espacio: anterior", () => setWs(W.cycleSpace(ws, -1)));
    commands.register("space.next", "Espacio: siguiente", () => setWs(W.cycleSpace(ws, 1)));
    commands.register("terminal.togglePassthrough", "Terminal: passthrough de teclas", () => (passthrough = !passthrough));
  }

  function keyContext() {
    const terminalFocus = document.activeElement?.hasAttribute("data-terminal-input") ?? false;
    return { terminalFocus, passthrough, resizeMode };
  }

  function onKeyDown(e) {
    if (e.isComposing) return;
    const command = keymap.resolve(chordFromEvent(e), keyContext());
    if (command && commands.run(command)) {
      e.preventDefault();
      e.stopPropagation();
      return;
    }
    if (resizeMode) {
      e.preventDefault();
      e.stopPropagation();
    }
  }

  function onKeyUp(e) {
    if (e.key !== "Control" || !mruCycling) return;
    mruCycling = false;
    setWs(W.selectTab(ws, tab.id));
  }

  async function loadKeys() {
    try {
      const text = await invoke("config_read", { name: "keys" });
      const next = new Keymap(undefined, text ? parseKeysJson(JSON.parse(text)) : []);
      const conflicts = next.conflicts();
      keymap = next;
      notice = conflicts.length ? `keys.json: conflicto en ${conflicts.map((c) => c.key).join(", ")}` : "";
    } catch (e) {
      notice = `keys.json inválido, se mantienen los atajos anteriores: ${e}`;
    }
  }

  function labelFor(t) {
    const focused = findPanel(t.tree, t.focus);
    const title = focused && titles[focused.id];
    if (t.title) return t.title;
    if (title) return title;
    const cwd = focused?.state.cwd ?? "";
    return cwd.split("/").filter(Boolean).pop() ?? "~";
  }

  $effect(() => {
    if (!tab) return;
    getCurrentWindow().setTitle(`${labelFor(tab)} — capy`).catch(() => {});
  });

  onMount(async () => {
    registerCommands();
    const [info, saved, bench] = await Promise.all([invoke("app_info"), invoke("state_load", { name: "workspace" }), benchConfig()]);
    home = info.home ?? "/";
    let initial = saved ? W.deserialize(saved, home) : W.emptyWorkspace(home);
    for (let i = 1; i < (bench.terminals ?? 1); i++) {
      initial = W.splitFocused(initial, W.terminalPanel(home), i % 2 ? "row" : "column");
    }
    ws = initial;
    await loadKeys();
    stopConfigWatch = await listen("config-changed", (event) => event.payload === "keys" && loadKeys());
    mark("ready");
  });

  onDestroy(() => stopConfigWatch?.());
</script>

<svelte:window onkeydowncapture={onKeyDown} onkeyup={onKeyUp} />

<div class="window">
  {#if ws}
    <TabBar
      spaces={ws.spaces}
      activeSpace={space.id}
      tabs={space.tabs}
      activeTab={tab.id}
      {labelFor}
      onSelectSpace={(id) => setWs({ ...ws, activeSpace: id })}
      onSelectTab={(id) => setWs(W.selectTab(ws, id))}
      onCloseTab={closeTab}
      onNewTab={() => commands.run("tab.new")}
    />
    <main>
      {#key tab.id}
        <LayoutView bind:this={layout} tree={tab.tree} focus={tab.focus} zoom={tab.zoom} onRatio={(tree) => setTab((t) => ({ ...t, tree }))}>
          {#snippet panel(p)}
            {#if p.kind === "terminal"}
              <TerminalPanel
                sessionId={p.state.sessionId ?? null}
                cwd={p.state.cwd ?? space.cwd}
                focused={p.id === tab.focus}
                passthrough={passthrough}
                onFocusRequest={() => p.id !== tab.focus && setTab((t) => ({ ...t, focus: p.id }))}
                onSession={(info) => patchPanelState(p.id, { sessionId: info.id, cwd: info.cwd ?? p.state.cwd })}
                onTitle={(title) => (titles = { ...titles, [p.id]: title })}
                onClosed={() => closePanel(p.id)}
              />
            {/if}
          {/snippet}
        </LayoutView>
      {/key}
      {#if resizeMode}
        <div class="mode">Resize · <kbd>←↓↑→</kbd> · <kbd>Esc</kbd> salir</div>
      {/if}
      {#if notice}
        <button class="notice" onclick={() => (notice = "")}>{notice}</button>
      {/if}
    </main>
  {/if}
</div>

<style>
  .window { display: flex; flex-direction: column; height: 100%; }
  main { position: relative; flex: 1; min-height: 0; }
  .mode { position: absolute; left: 50%; top: 10px; transform: translateX(-50%); padding: 4px 12px; border-radius: 4px; background: var(--accent); color: var(--accent-fg); z-index: 5; pointer-events: none; }
  .notice { position: absolute; right: 12px; bottom: 12px; max-width: 480px; padding: 6px 10px; border-radius: 4px; background: var(--bg-elevated); border: 1px solid var(--warning); color: var(--warning); text-align: left; cursor: pointer; z-index: 5; }
  kbd { font-family: var(--font-mono); font-size: 11px; }
</style>
