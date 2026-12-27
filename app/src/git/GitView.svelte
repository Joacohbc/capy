<script>
  import { hasFeature } from "@/lib/platform.js";
  import Icon from "@/lib/Icon.svelte";
  import { invoke } from "@/lib/ipc.js";
  import { iconUrl } from "@/icons/icons.js";
  import { sections, splitPath } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  let { status, remoteHost = null, model, iconsReady = false, scanDepth = 3, scanning = false, onScanRepos = () => {}, onOpenDiff, onOpenFile, onRefresh, onNotice, onConfirm } = $props();

  let busy = $state("");
  let menuOpen = $state(false);
  let scanOpen = $state(false);
  let depth = $state(3);

  $effect(() => {
    depth = scanDepth;
  });

  function runScan() {
    const n = Math.max(1, Math.min(8, Math.round(Number(depth) || scanDepth || 3)));
    depth = n;
    onScanRepos(n);
  }

  const groups = $derived(status ? sections(status.entries) : { merge: [], staged: [], changes: [] });
  const root = $derived(status?.root ?? "");

  async function act(label, fn) {
    busy = label;
    try {
      const result = await fn();
      if (typeof result === "string" && result) onNotice(result);
    } catch (e) {
      onNotice(String(e));
    } finally {
      busy = "";
      onRefresh();
    }
  }

  const files = (action, items) => act(action, () => invoke("git_files", { root, paths: items.map((i) => i.path), action, host: remoteHost }));

  function discard(items) {
    const untracked = items.filter((i) => i.entry.untracked);
    const tracked = items.filter((i) => !i.entry.untracked);
    const names = items.map((i) => i.path);
    onConfirm({
      message: untracked.length && !tracked.length
        ? (items.length === 1 ? t("¿Borrar «{name}»? No está versionado.", { name: names[0] }) : t("¿Borrar {n} archivos sin versionar?", { n: items.length }))
        : (items.length === 1 ? t("¿Descartar los cambios de «{name}»?", { name: names[0] }) : t("¿Descartar los cambios de {n} archivos?", { n: items.length })),
      detail: (items.length > 1 ? names.join("\n") + "\n\n" : "") + (untracked.length ? t("Los archivos sin versionar van a la papelera.") : t("Esta acción no se puede deshacer.")),
      action: untracked.length && !tracked.length ? t("Borrar") : t("Descartar"),
      run: () => act("discard", async () => {
        if (tracked.length) await invoke("git_files", { root, paths: tracked.map((i) => i.path), action: "discard", host: remoteHost });
        if (untracked.length) await invoke("git_files", { root, paths: untracked.map((i) => i.path), action: "delete", host: remoteHost });
      }),
    });
  }

  async function commit(mode, push = false) {
    menuOpen = false;
    if (mode === "amend" && (await invoke("git_head_pushed", { root, host: remoteHost }).catch(() => false))) {
      onConfirm({
        message: t("El último commit ya está publicado"),
        detail: t("Hacer amend reescribe historia compartida y obliga a un push forzado."),
        action: t("Amend igualmente"),
        run: () => doCommit(mode, push),
      });
      return;
    }
    doCommit(mode, push);
  }

  function doCommit(mode, push) {
    act("commit", async () => {
      const summary = await invoke("git_commit", { root, message: model.message, mode, host: remoteHost });
      model.message = "";
      if (!push) return `Commit ${summary}`;
      await invoke("git_push", { root, host: remoteHost });
      return t("Commit {summary} publicado", { summary });
    });
  }

  async function prefillAmend() {
    if (model.message.trim()) return;
    model.message = (await invoke("git_last_message", { root, host: remoteHost }).catch(() => null)) ?? "";
  }

  function onMessageKey(e) {
    if (e.key === "Enter" && e.ctrlKey) {
      e.preventDefault();
      commit("smart");
    }
  }

  function toggle(name) {
    model.collapsed = { ...model.collapsed, [name]: !model.collapsed[name] };
  }
</script>

{#snippet row(item)}
  {@const parts = splitPath(item.path)}
  <div class="row" role="button" tabindex="-1" title={item.entry.orig ? `${item.entry.orig} → ${item.path}` : item.path} onclick={() => onOpenDiff(item)} onkeydown={() => {}}>
    {#if iconsReady}<img src={iconUrl(parts.name)} alt="" width="16" height="16" />{/if}
    <span class="name" class:deleted={item.letter === "D"} style="color:{item.color}">{parts.name}</span>
    <span class="dir">{parts.dir}</span>
    <span class="tools">
      {#if item.letter !== "D"}<button title={t("Abrir archivo")} onclick={(e) => { e.stopPropagation(); onOpenFile(`${root}/${item.path}`); }}><Icon name="external" size={14} /></button>{/if}
      {#if item.staged}
        <button title={t("Quitar del stage")} onclick={(e) => { e.stopPropagation(); files("unstage", [item]); }}><Icon name="unstage" size={14} /></button>
      {:else}
        <button title={item.entry.untracked ? t("Borrar") : t("Descartar cambios")} onclick={(e) => { e.stopPropagation(); discard([item]); }}><Icon name="discard" size={14} /></button>
        <button title={t("Agregar al stage")} onclick={(e) => { e.stopPropagation(); files("stage", [item]); }}><Icon name="stage" size={14} /></button>
      {/if}
    </span>
    <span class="letter" style="color:{item.color}">{item.letter}</span>
  </div>
{/snippet}

{#snippet section(name, title, items, actions)}
  {#if items.length}
    <div class="section">
      <div class="head" role="button" tabindex="-1" onclick={() => toggle(name)} onkeydown={() => {}}>
        <span class="chevron" class:open={!model.collapsed[name]}><Icon name="chevronRight" size={12} /></span>
        <span class="title">{title}</span>
        <span class="tools">{@render actions()}</span>
        <span class="count">{items.length}</span>
      </div>
      {#if !model.collapsed[name]}
        {#each items as item (item.key)}{@render row(item)}{/each}
      {/if}
    </div>
  {/if}
{/snippet}

<div class="git">
  {#if !status}
    <p class="empty">{t("La carpeta del espacio no es un repositorio git.")}</p>
    <div class="scan-box">
      <label class="scan-depth">
        <span>{t("Profundidad")}</span>
        <input type="number" min="1" max="8" step="1" bind:value={depth} disabled={scanning} />
      </label>
      <button class="scan-btn" disabled={scanning} onclick={runScan}>
        <Icon name="search" size={14} />
        {scanning ? t("Buscando…") : t("Buscar repositorios")}
      </button>
    </div>
  {:else}
    <div class="branch">
      <span class="name" title={status.upstream ?? t("sin upstream")}><Icon name="branch" size={13} /> {status.branch ?? t("HEAD separado")}</span>
      <button title="Pull" disabled={!!busy} onclick={() => act("pull", () => invoke("git_pull", { root, host: remoteHost }))}><Icon name="pull" size={14} />{status.behind || ""}</button>
      <button title="Push" disabled={!!busy} onclick={() => act("push", () => invoke("git_push", { root, host: remoteHost }))}><Icon name="push" size={14} />{status.ahead || ""}</button>
      <button title={t("Buscar repositorios en subcarpetas")} class:on={scanOpen} onclick={() => (scanOpen = !scanOpen)}><Icon name="search" size={14} /></button>
      <button title={t("Actualizar")} onclick={onRefresh}><Icon name="refresh" size={14} /></button>
      {#if hasFeature("desktopApps")}
        <button title={t("Abrir en VS Code")} onclick={() => invoke("open_in_vscode", { path: root }).catch((e) => onNotice(String(e)))}><Icon name="code" size={14} /></button>
      {/if}
    </div>
    {#if scanOpen}
      <div class="scan-bar">
        <label class="scan-depth">
          <span>{t("Profundidad")}</span>
          <input type="number" min="1" max="8" step="1" bind:value={depth} disabled={scanning} />
        </label>
        <button class="scan-go" disabled={scanning} onclick={runScan}>{scanning ? t("Buscando…") : t("Buscar")}</button>
      </div>
    {/if}
    <div class="commit">
      <textarea bind:value={model.message} onkeydown={onMessageKey} placeholder={t("Mensaje (Ctrl+Enter para commit)")} rows="3" spellcheck="false"></textarea>
      <div class="split">
        <button class="main" disabled={!!busy} onclick={() => commit("smart")}>{busy === "commit" ? t("Haciendo commit…") : groups.staged.length ? "Commit" : t("Commit (todo)")}</button>
        <button class="more" aria-label={t("Más opciones de commit")} disabled={!!busy} onclick={() => (menuOpen = !menuOpen)}><Icon name="chevronDown" size={14} /></button>
        {#if menuOpen}
          <div class="menu">
            <button onclick={() => commit("staged")}>{t("Commit solo staged")}</button>
            <button onclick={() => commit("smart", true)}>{t("Commit y push")}</button>
            <button onclick={async () => { await prefillAmend(); commit("amend"); }}>{t("Amend del último commit")}</button>
          </div>
        {/if}
      </div>
    </div>
    <div class="list">
      {#snippet mergeActions()}<span></span>{/snippet}
      {#snippet stagedActions()}
        <button title={t("Quitar todo del stage")} onclick={(e) => { e.stopPropagation(); files("unstage", groups.staged); }}><Icon name="unstage" size={14} /></button>
      {/snippet}
      {#snippet changesActions()}
        <button title={t("Descartar todo")} onclick={(e) => { e.stopPropagation(); discard(groups.changes); }}><Icon name="discard" size={14} /></button>
        <button title={t("Agregar todo al stage")} onclick={(e) => { e.stopPropagation(); files("stage", groups.changes); }}><Icon name="stage" size={14} /></button>
      {/snippet}
      {@render section("merge", "Merge", groups.merge, mergeActions)}
      {@render section("staged", "Staged", groups.staged, stagedActions)}
      {@render section("changes", t("Cambios"), groups.changes, changesActions)}
      {#if !status.entries.length}<p class="empty">{t("Sin cambios.")}</p>{/if}
    </div>
  {/if}
</div>

<style>
  .git { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .branch { display: flex; align-items: center; gap: 4px; padding: 0 8px 6px; }
  .branch .name { display: flex; align-items: center; gap: 4px; flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-size: 12px; }
  button { background: none; border: 0; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); font: inherit; }
  button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  button:disabled { opacity: 0.5; cursor: default; }
  .branch button { display: flex; align-items: center; gap: 2px; padding: 2px 5px; font-size: 11px; }
  .branch button.on { background: var(--bg-selected); color: var(--fg); }
  .scan-box { display: flex; flex-direction: column; gap: 8px; padding: 4px 12px 12px; }
  .scan-bar { display: flex; align-items: center; justify-content: space-between; gap: 6px; padding: 0 8px 6px; }
  .scan-depth { display: flex; align-items: center; gap: 6px; font-size: 11px; color: var(--fg-muted); }
  .scan-depth input { width: 46px; height: 24px; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 0 6px; font: inherit; font-variant-numeric: tabular-nums; outline: none; }
  .scan-depth input:focus { border-color: var(--accent); }
  .scan-btn { display: flex; align-items: center; justify-content: center; gap: 6px; height: 28px; padding: 0 10px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font-size: 12px; }
  .scan-btn:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--line-focus); }
  .scan-go { height: 24px; padding: 0 8px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); font-size: 11px; }
  .scan-go:hover:not(:disabled) { background: var(--bg-hover); border-color: var(--line-focus); }
  .commit { padding: 0 8px 8px; display: flex; flex-direction: column; gap: 6px; }
  textarea { resize: vertical; min-height: 40px; background: var(--bg-input, var(--bg)); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 4px 6px; font: inherit; outline: none; }
  textarea:focus { border-color: var(--accent); }
  .split { position: relative; display: flex; }
  .split .main { flex: 1; background: var(--accent); color: var(--accent-fg); padding: 4px; border-radius: var(--radius-ctl) 0 0 3px; }
  .split .more { background: var(--accent); color: var(--accent-fg); border-left: 1px solid color-mix(in srgb, var(--accent-fg) 30%, transparent); border-radius: 0 3px 3px 0; padding: 0 6px; display: grid; place-items: center; }
  .split .main:hover:not(:disabled), .split .more:hover:not(:disabled) { background: color-mix(in srgb, var(--accent) 85%, white); color: var(--accent-fg); }
  .menu { position: absolute; top: 100%; right: 0; left: 0; margin-top: 2px; background: var(--bg-raised); border: 1px solid var(--border); border-radius: var(--radius-ctl); display: flex; flex-direction: column; padding: 4px; z-index: 3; }
  .menu button { text-align: left; padding: 4px 8px; color: var(--fg); }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .head, .row { display: flex; align-items: center; gap: 6px; height: var(--list-row, 26px); margin: 0 6px; padding: 0 8px; border-radius: var(--radius-ctl); cursor: pointer; white-space: nowrap; }
  .head { font-size: 11px; font-weight: 600; color: var(--fg-muted); }
  .head:hover, .row:hover { background: var(--bg-hover); }
  .chevron { width: 12px; height: 12px; transition: transform 80ms; }
  .chevron.open { transform: rotate(90deg); }
  .head .title { flex: 1; }
  .count { font-size: 10px; padding: 0 6px; border-radius: 8px; background: var(--bg-selected); font-weight: normal; }
  .row { padding-left: 22px; }
  .row .name { flex-shrink: 0; }
  .row .name.deleted { text-decoration: line-through; }
  .row .dir { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; color: var(--fg-muted); font-size: 11px; }
  .tools { display: none; gap: 2px; }
  .head:hover .tools, .row:hover .tools { display: flex; }
  .tools button { width: 20px; height: 20px; padding: 0; display: grid; place-items: center; }
  .letter { width: 12px; text-align: center; font-size: 11px; font-weight: 600; }
</style>
