<script>
  import { openUrl as openLink } from "@/lib/links.js";
  import { onDestroy, untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Combo from "@/lib/Combo.svelte";
  import Icon from "@/lib/Icon.svelte";
  import { checkSummary, compareOverview, compareTotals, defaultCompareBase, dateTimeAgo, isLocalRef, isPinnedCompare, LOCAL_REF, shortRef, syncCompareRoot } from "@/git/model.js";
  import { t, tn } from "@/lib/i18n.js";

  let {
    root,
    remoteHost = null,
    currentBranch = null,
    model,
    gitTick = 0,
    iconsReady = false,
    onOpenCompareFile,
    onOpenCompareMultiDiff = null,
    onOpenPrMultiDiff = null,
  } = $props();

  let refs = $state([]);
  let summary = $state(null);
  let loading = $state(false);
  let error = $state("");
  let generation = 0;
  let refsGen = 0;
  let tickTimer = null;
  let seenTick = null;

  const totals = $derived(compareTotals(summary?.files));
  let prInfo = $state(null);
  let prInfoError = $state("");
  let prInfoGen = 0;
  let prInfoTimer = null;
  const checks = $derived(checkSummary(prInfo?.checks));
  const REVIEW = {
    APPROVED: () => t("aprobado"),
    CHANGES_REQUESTED: () => t("cambios pedidos"),
    REVIEW_REQUIRED: () => t("revisión pendiente"),
  };
  const CHECK_ICON = { success: "check", failure: "close", pending: "pending", skipped: "skipped", neutral: "neutral" };

  async function loadPrInfo() {
    clearTimeout(prInfoTimer);
    const number = model.pr?.number;
    const gen = ++prInfoGen;
    if (number == null) {
      prInfo = null;
      prInfoError = "";
      return;
    }
    try {
      const info = await invoke("gh_pr_info", { root, number, host: remoteHost });
      if (gen !== prInfoGen) return;
      prInfo = info;
      prInfoError = "";
      // Running checks change on their own: poll gently until they all finish.
      if (checkSummary(info.checks).running) prInfoTimer = setTimeout(loadPrInfo, 15000);
    } catch (e) {
      if (gen === prInfoGen) prInfoError = String(e);
    }
  }

  const when = (iso) => (iso ? dateTimeAgo(Date.parse(iso) / 1000) : "");
  const openUrl = (url) => url && openLink(url).catch(() => {});
  const overview = $derived(compareOverview(summary));
  const STATUS_LABELS = [
    ["A", () => t("agregados")],
    ["M", () => t("modificados")],
    ["D", () => t("eliminados")],
    ["R", () => t("renombrados")],
  ];
  const refOptions = $derived([
    { value: LOCAL_REF, label: t("local (estado actual)") },
    ...refs.map((r) => ({ value: r, label: r })),
  ]);
  const localBase = $derived(isLocalRef(model.base));
  const effectiveThreeDot = $derived(model.threeDot && !localBase);

  async function loadRefs() {
    const gen = ++refsGen;
    try {
      const list = await invoke("git_refs", { root, host: remoteHost });
      if (gen !== refsGen) return;
      refs = Array.isArray(list) ? list : [];
      if (!model.head) model.head = currentBranch || "HEAD";
      if (!model.base) model.base = defaultCompareBase(refs, model.head);
    } catch {
      if (gen === refsGen) refs = [];
    }
  }

  async function loadCompare() {
    const base = model.base?.trim();
    const head = model.head?.trim();
    if (!base || !head) {
      summary = null;
      error = "";
      return;
    }
    const gen = ++generation;
    loading = true;
    try {
      const result = await invoke("git_compare_files", {
        root,
        base,
        head,
        threeDot: effectiveThreeDot,
        host: remoteHost,
      });
      if (gen !== generation) return;
      summary = result;
      error = "";
    } catch (e) {
      if (gen !== generation) return;
      summary = null;
      error = String(e);
    } finally {
      if (gen === generation) loading = false;
    }
  }

  function swap() {
    const prev = model.base;
    model.base = model.head;
    model.head = prev;
    model.pr = null;
  }

  function reload() {
    loadRefs().then(loadCompare);
  }

  $effect(() => {
    const r = root;
    untrack(() => {
      if (syncCompareRoot(model, r)) {
        summary = null;
        error = "";
        prInfo = null;
        prInfoError = "";
      }
      loadRefs();
    });
  });

  $effect(() => {
    void root;
    void model.base;
    void model.head;
    void model.threeDot;
    untrack(loadCompare);
  });

  // A repo change only matters while a side is a moving ref (branch, tag, HEAD~n); two commit
  // hashes never change. Debounced because a commit or checkout fires several ticks in a row.
  $effect(() => {
    const next = gitTick;
    untrack(() => {
      const first = seenTick === null;
      if (next === seenTick) return;
      seenTick = next;
      if (first) return;
      clearTimeout(tickTimer);
      tickTimer = setTimeout(() => {
        if (isPinnedCompare(model.base, model.head)) loadRefs();
        else reload();
      }, 400);
    });
  });

  $effect(() => {
    void root;
    void model.pr?.number;
    untrack(() => {
      prInfo = null;
      loadPrInfo();
    });
  });

  onDestroy(() => {
    clearTimeout(tickTimer);
    clearTimeout(prInfoTimer);
    prInfoGen++;
  });
</script>

<div class="compare">
  {#if model.pr}
    <div class="pr-banner" title={model.pr.title}>
      <button type="button" class="fold" title={model.prOpen === false ? t("Mostrar detalles del PR") : t("Ocultar detalles del PR")} aria-label={model.prOpen === false ? t("Mostrar detalles del PR") : t("Ocultar detalles del PR")} onclick={() => (model.prOpen = model.prOpen === false)}>
        <span class="chev" class:open={model.prOpen !== false}><Icon name="chevronRight" size={12} /></span>
      </button>
      <span class="pr-num">PR #{model.pr.number}</span>
      <span class="pr-title">{model.pr.title}</span>
      {#if model.pr.url}
        <button type="button" class="icon-btn" title={t("Abrir en navegador")} aria-label={t("Abrir en navegador")} onclick={() => openUrl(model.pr.url)}><Icon name="external" size={13} /></button>
      {/if}
      <button type="button" class="icon-btn" title={t("Dejar de comparar el PR")} aria-label={t("Dejar de comparar el PR")} onclick={() => (model.pr = null)}><Icon name="close" size={13} /></button>
    </div>
    <div class="pr-refs"><span class="mono">{model.pr.baseRefName}</span> ← <span class="mono">{model.pr.headRefName}</span></div>
    {#if model.prOpen !== false}
    <div class="pr-info">
      {#if prInfoError}
        <p class="faint">{prInfoError}</p>
      {:else if !prInfo}
        <p class="faint">{t("Cargando información del PR…")}</p>
      {:else}
        <div class="line">
          <Icon name="user" size={12} />
          <span class="grow">{prInfo.author} · {t("abierto {time}", { time: when(prInfo.createdAt) })}</span>
          {#if prInfo.isDraft}<span class="chip">{t("borrador")}</span>{/if}
          {#if REVIEW[prInfo.reviewDecision]}<span class="chip review {prInfo.reviewDecision.toLowerCase()}">{REVIEW[prInfo.reviewDecision]()}</span>{/if}
          {#if prInfo.mergeState === "DIRTY"}<span class="chip review changes_requested">{t("con conflictos")}</span>{/if}
        </div>

        <div class="h4 fold-head" role="button" tabindex="-1" onclick={() => (model.checksOpen = model.checksOpen === false)} onkeydown={() => {}}>
          <span class="chev" class:open={model.checksOpen !== false}><Icon name="chevronRight" size={10} /></span>
          {t("Checks")}
          {#if checks.sorted.length}
            <span class="counts">
              {#if checks.counts.success}<span class="ck success"><Icon name="check" size={12} /> {checks.counts.success}</span>{/if}
              {#if checks.counts.failure}<span class="ck failure"><Icon name="close" size={12} /> {checks.counts.failure}</span>{/if}
              {#if checks.counts.pending}<span class="ck pending"><Icon name="pending" size={12} /> {checks.counts.pending}</span>{/if}
              {#if checks.counts.skipped}<span class="ck skipped"><Icon name="skipped" size={12} /> {checks.counts.skipped}</span>{/if}
            </span>
          {/if}
          <button type="button" class="icon-btn mini" title={t("Actualizar")} aria-label={t("Actualizar")} onclick={(e) => { e.stopPropagation(); loadPrInfo(); }}><Icon name="refresh" size={11} /></button>
        </div>
        {#if model.checksOpen !== false}
        {#each checks.sorted as c (`${c.workflow}/${c.name}`)}
          <div class="line check" class:link={c.url} role="button" tabindex="-1" title={c.workflow ? `${c.workflow} · ${c.name}` : c.name} onclick={() => openUrl(c.url)} onkeydown={() => {}}>
            <span class="ck {c.state}" class:spin={c.state === "pending"}><Icon name={CHECK_ICON[c.state] ?? "neutral"} size={12} /></span>
            <span class="grow">{c.name}</span>
            {#if c.workflow}<span class="faint">{c.workflow}</span>{/if}
          </div>
        {:else}
          <p class="faint">{t("Sin checks.")}</p>
        {/each}
        {/if}

        <div class="h4 fold-head" role="button" tabindex="-1" onclick={() => (model.prCommitsOpen = model.prCommitsOpen === false)} onkeydown={() => {}}>
          <span class="chev" class:open={model.prCommitsOpen !== false}><Icon name="chevronRight" size={10} /></span>
          {tn(prInfo.commitCount, "{n} commit", "{n} commits")}
        </div>
        {#if model.prCommitsOpen !== false}
        {#each [[t("Primero"), prInfo.firstCommit], [t("Último"), prInfo.lastCommit]] as [label, c] (label)}
          {#if c && !(label === t("Último") && prInfo.commitCount < 2)}
            <div class="line commit" title={`${c.oid}\n${c.headline}`}>
              <span class="faint tag">{label}</span>
              <span class="mono faint">{c.oid.slice(0, 7)}</span>
              <span class="grow">{c.headline}</span>
            </div>
            <div class="line sub"><span class="faint">{c.author} · {when(c.date)}</span></div>
          {/if}
        {/each}
        {/if}
      {/if}
    </div>
    {/if}
  {/if}
  <div class="controls">
    <div class="ref-row">
      <span class="label">{t("Base")}</span>
      <Combo
        wide
        allowCustom
        value={model.base}
        options={refOptions}
        placeholder={t("Rama, tag o commit…")}
        searchPlaceholder={t("Buscar o escribir ref…")}
        onChange={(v) => { model.base = v; model.pr = null; }}
      />
    </div>
    <div class="ref-row">
      <span class="label">{t("Head")}</span>
      <Combo
        wide
        allowCustom
        value={model.head}
        options={refOptions}
        placeholder={t("Rama, tag o commit…")}
        searchPlaceholder={t("Buscar o escribir ref…")}
        onChange={(v) => { model.head = v; model.pr = null; }}
      />
    </div>
    <div class="toolbar">
      <button
        type="button"
        class="mode"
        class:on={effectiveThreeDot}
        disabled={localBase}
        title={localBase ? t("No aplica cuando la base es local; usa comparación directa") : t("Cambios desde el ancestro común (como un PR)")}
        onclick={() => (model.threeDot = true)}
      >base…head</button>
      <button
        type="button"
        class="mode"
        class:on={!effectiveThreeDot}
        title={t("Diferencia directa entre ambos árboles")}
        onclick={() => { model.threeDot = false; model.pr = null; }}
      >base..head</button>
      <span class="spacer"></span>
      <button type="button" class="icon-btn" title={t("Invertir referencias")} aria-label={t("Invertir referencias")} onclick={swap}><Icon name="swap" size={14} /></button>
      <button type="button" class="icon-btn" class:spinning={loading} disabled={loading} title={loading ? t("Cargando…") : t("Actualizar")} aria-label={loading ? t("Cargando…") : t("Actualizar")} onclick={reload}><Icon name="refresh" size={14} /></button>
    </div>
  </div>

  {#if summary && !error}
    {#if summary.files.length > 0 && onOpenCompareMultiDiff}
      <div class="summary">
        <button
          type="button"
          class="view-all primary"
          title={t("Ver todos los cambios")}
          onclick={() => (model.pr && onOpenPrMultiDiff ? onOpenPrMultiDiff(model.pr) : onOpenCompareMultiDiff({ base: model.base, head: model.head, threeDot: effectiveThreeDot }))}
        ><Icon name="split" size={13} /> {t("Ver todos los cambios")}</button>
      </div>
    {/if}
    {#if summary.truncated}
      <p class="warn">{t("Se muestran los primeros {n} archivos.", { n: summary.files.length })}</p>
    {/if}
  {/if}

  <div class="list" class:stale={loading && summary} aria-busy={loading}>
    {#if error}
      <p class="empty error">{error}</p>
    {:else if loading && !summary}
      <p class="empty">{t("Cargando…")}</p>
    {:else if summary && !summary.files.length}
      <p class="empty">{t("Sin diferencias entre {base} y {head}.", { base: shortRef(model.base), head: shortRef(model.head) })}</p>
    {:else if summary}
      <div class="overview">
        <div class="tiles">
          <div class="tile"><span class="num">{summary.files.length}</span><span class="cap">{t("archivos")}</span></div>
          <div class="tile"><span class="num"><span class="adds">+{totals.additions}</span> <span class="dels">-{totals.deletions}</span></span><span class="cap">{t("líneas")}</span></div>
          <div class="tile"><span class="num">{summary.commits}</span><span class="cap">{t("commits")}</span></div>
        </div>
        {#if totals.additions + totals.deletions > 0}
          <div class="ratio" title={t("Líneas agregadas frente a quitadas")}>
            <span class="adds-bar" style="flex:{totals.additions}"></span><span class="dels-bar" style="flex:{totals.deletions}"></span>
          </div>
        {/if}

        <div class="chips">
          {#each STATUS_LABELS as [code, label] (code)}
            {#if overview.byStatus[code]}
              <span class="chip"><span class="status s{code}">{code}</span> {overview.byStatus[code]} {label()}</span>
            {/if}
          {/each}
        </div>

        {#if overview.dirs.length}
          <h4>{t("Carpetas con más cambios")}</h4>
          {#each overview.dirs as d (d.dir)}
            <div class="line" title={d.dir || "/"}>
              <span class="grow mono">{d.dir || "/"}</span>
              <span class="faint">{tn(d.files, "{n} archivo", "{n} archivos")}</span>
              <span class="mono">{d.lines}</span>
            </div>
            <div class="bar"><span style="width:{(d.lines / Math.max(1, overview.dirs[0].lines)) * 100}%"></span></div>
          {/each}
        {/if}

        {#if overview.authors.length}
          <h4>{t("Autores")}</h4>
          {#each overview.authors as a (a.name)}
            <div class="line">
              <Icon name="user" size={12} />
              <span class="grow">{a.name}</span>
              <span class="faint nowrap">{tn(a.commits, "{n} commit", "{n} commits")}</span>
            </div>
            <div class="line sub2"><span class="faint">{t("último: {time}", { time: dateTimeAgo(a.last) })}</span></div>
          {/each}
        {/if}

        {#if summary.log?.length}
          <h4>{t("Commits")}</h4>
          {#each summary.log as c (c.hash)}
            <div class="commit-item" title={`${c.short} · ${c.author}\n${c.subject}`}>
              <div class="line"><span class="grow">{c.subject}</span></div>
              <div class="line sub2"><span class="faint grow"><span class="mono">{c.short}</span> · {c.author} · {dateTimeAgo(c.time)}</span></div>
            </div>
          {/each}
          {#if summary.commits > summary.log.length}
            <p class="faint more">{t("y {n} más", { n: summary.commits - summary.log.length })}</p>
          {/if}
        {/if}
      </div>
    {/if}
  </div>
</div>

<style>
  .compare { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .controls { display: flex; flex-direction: column; gap: 6px; padding: 0 10px 8px; }
  .pr-info + .controls, .pr-refs + .controls { padding-top: 10px; }
  .ref-row { display: grid; grid-template-columns: 38px 1fr; align-items: center; gap: 6px; }
  .label { font-size: 11px; color: var(--fg-muted); }
  .toolbar { display: flex; align-items: center; gap: 4px; }
  .mode { height: 24px; padding: 0 7px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg-muted); font: inherit; font-size: 11px; font-family: var(--font-mono); cursor: pointer; }
  .mode:hover { color: var(--fg); border-color: var(--line-focus); }
  .mode.on { color: var(--fg); border-color: var(--accent); background: color-mix(in srgb, var(--accent) 18%, var(--bg-raised)); }
  .icon-btn { width: 26px; height: 26px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; padding: 0; }
  .icon-btn:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .icon-btn:disabled { opacity: 0.5; cursor: default; }
  .spacer { flex: 1; min-width: 0; }
  .summary { display: flex; align-items: center; gap: 6px; padding: 4px 10px 6px; font-size: 11px; color: var(--fg-muted); border-bottom: 1px solid var(--line); font-variant-numeric: tabular-nums; }
  .view-all { display: inline-flex; align-items: center; gap: 3px; height: 20px; padding: 0 6px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-chip); color: var(--fg); font: inherit; font-size: 10px; cursor: pointer; flex-shrink: 0; }
  .view-all:hover { background: var(--bg-hover); border-color: var(--line-focus); }
  .view-all.primary { flex: 1; justify-content: center; height: 26px; font-size: 12px; gap: 6px; }
  .warn { margin: 0; padding: 4px 10px; font-size: 11px; color: var(--warning); border-bottom: 1px solid var(--line); }
  .list { flex: 1; min-height: 0; overflow: auto; transition: opacity var(--ease); }
  .pr-banner { display: flex; align-items: center; gap: 6px; padding: 6px 10px 0; font-size: 12px; min-width: 0; }
  .pr-num { flex-shrink: 0; font-weight: 600; color: var(--accent); }
  .pr-title { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; font-weight: 600; }
  .pr-refs { padding: 0 10px 4px; font-size: 11px; color: var(--fg-muted); white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .fold { display: grid; place-items: center; width: 18px; height: 18px; margin-left: -4px; padding: 0; background: none; border: 0; color: var(--fg-faint); cursor: pointer; border-radius: var(--radius-ctl); flex-shrink: 0; }
  .fold:hover { background: var(--bg-hover); color: var(--fg); }
  .chev { display: inline-grid; place-items: center; transition: transform var(--ease); }
  .chev.open { transform: rotate(90deg); }
  .fold-head { cursor: pointer; user-select: none; }
  .fold-head:hover { color: var(--fg-muted); }
  .nowrap { white-space: nowrap; flex-shrink: 0; }
  .pr-info { padding: 0 10px 10px; display: flex; flex-direction: column; gap: 2px; font-size: 12px; border-bottom: 1px solid var(--line); }
  .pr-info .h4 { display: flex; align-items: center; gap: 6px; }
  .counts { display: inline-flex; gap: 6px; text-transform: none; letter-spacing: 0; font-weight: 500; }
  .icon-btn.mini { margin-left: auto; width: 18px; height: 18px; }
  .ck { font-size: 11px; width: 12px; display: inline-flex; align-items: center; justify-content: center; gap: 3px; flex-shrink: 0; }
  .counts .ck { width: auto; }
  .ck.success { color: var(--success); }
  .ck.failure { color: var(--danger); }
  .ck.pending { color: var(--warning); }
  .ck.skipped, .ck.neutral { color: var(--fg-faint); }
  .ck.spin { animation: pulse 1.2s ease-in-out infinite; }
  @keyframes pulse { 50% { opacity: 0.3; } }
  .line.check.link { cursor: pointer; border-radius: var(--radius-ctl); }
  .line.check.link:hover { background: var(--bg-hover); }
  .line.sub2 { min-height: 15px; margin-top: -3px; padding-left: 18px; }
  .commit-item .line.sub2 { padding-left: 0; }
  .commit-item { padding: 2px 0; }
  .line.sub { min-height: 16px; padding-left: 52px; }
  .tag { width: 46px; flex-shrink: 0; }
  .chip.review { color: var(--fg); }
  .chip.review.approved { border-color: var(--success); color: var(--success); }
  .chip.review.changes_requested { border-color: var(--danger); color: var(--danger); }
  .overview { padding: 8px 10px 12px; display: flex; flex-direction: column; gap: 4px; font-size: 12px; }
  .tiles { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 1.9fr) minmax(0, 1fr); gap: 6px; }
  .tile { display: flex; flex-direction: column; gap: 2px; padding: 6px 8px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-card); min-width: 0; }
  .tile .num { font-family: var(--font-mono); font-size: 14px; font-weight: 600; white-space: nowrap; overflow: hidden; text-overflow: ellipsis; }
  .tile .cap { font-size: 10px; color: var(--fg-faint); }
  .ratio { display: flex; height: 4px; border-radius: 2px; overflow: hidden; margin: 4px 0 2px; }
  .adds-bar { background: var(--git-added, #73c991); }
  .dels-bar { background: var(--git-deleted, #c74e39); }
  .chips { display: flex; flex-wrap: wrap; gap: 4px; margin: 4px 0; }
  .chip { display: inline-flex; align-items: center; gap: 4px; padding: 1px 6px; border: 1px solid var(--line); border-radius: var(--radius-chip); font-size: 11px; color: var(--fg-muted); }
  .status { font-size: 10px; font-weight: 600; color: var(--git-modified, #e2c08d); }
  .status.sA { color: var(--git-added, #73c991); }
  .status.sR { color: var(--git-added, #73c991); }
  .status.sD { color: var(--git-deleted, #c74e39); }
  h4, .h4 { margin: 10px 0 2px; font-size: 10px; font-weight: 600; letter-spacing: 0.04em; text-transform: uppercase; color: var(--fg-faint); }
  .line { display: flex; align-items: center; gap: 6px; min-height: 22px; white-space: nowrap; }
  .line .grow { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; }
  .mono { font-family: var(--font-mono); font-size: 11px; }
  .faint { color: var(--fg-faint); font-size: 11px; }
  .bar { height: 2px; background: var(--line); border-radius: 1px; margin-bottom: 2px; }
  .bar span { display: block; height: 100%; background: var(--accent); border-radius: 1px; }
  .more { margin: 2px 0 0; }
  .list.stale { opacity: 0.45; pointer-events: none; }
  .icon-btn.spinning :global(svg) { animation: spin 0.8s linear infinite; }
  @keyframes spin { to { transform: rotate(360deg); } }
  .adds { color: var(--git-added, #73c991); }
  .dels { color: var(--git-deleted, #c74e39); }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .error { color: var(--danger); }
</style>
