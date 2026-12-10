<script>
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import GitView from "@/git/GitView.svelte";
  import CompareView from "@/git/CompareView.svelte";
  import StashView from "@/git/StashView.svelte";
  import HistoryView from "@/git/HistoryView.svelte";
  import PrView from "@/git/PrView.svelte";
  import { groupReposWithWorktrees, repoLabel, prCompareModel } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  let {
    status,
    statuses = [],
    addedRepos = [],
    spaceCwd = "",
    scanDepth = 3,
    scanning = false,
    remoteHost = null,
    model,
    gitTick = 0,
    iconsReady = false,
    onSelectRepo = () => {},
    onAddRepo = () => {},
    onRemoveRepo = () => {},
    onScanRepos = () => {},
    onOpenDiff,
    onOpenCommitFile,
    onOpenCompareFile,
    onOpenCompareMultiDiff = null,
    onOpenPrFile,
    onOpenPrMultiDiff = null,
    onOpenFile,
    onRefresh,
    onNotice,
    onConfirm,
    followHint = null,
  } = $props();

  let gh = $state(true);
  let worktreesByRoot = $state({});
  let repoMenuOpen = $state(false);

  const TABS = [
    ["changes", t("Cambios")],
    ["compare", t("Comparar")],
    ["stash", "Stash"],
    ["history", t("Historial")],
    ["prs", "PRs"],
  ];

  const addedSet = $derived(new Set(addedRepos));
  const repoGroups = $derived(groupReposWithWorktrees(statuses, worktreesByRoot));
  const hasAvailableWorktrees = $derived(repoGroups.some((g) => g.children.some((c) => c.kind === "available")));
  const showRepoBar = $derived(Boolean(status) && (statuses.length > 1 || addedRepos.length > 0 || hasAvailableWorktrees));

  $effect(() => {
    const h = remoteHost;
    invoke("gh_available_cmd", { host: h }).then((ok) => (gh = ok)).catch(() => {});
  });

  $effect(() => {
    const roots = statuses.map((s) => s.root);
    const h = remoteHost;
    void gitTick;
    if (!roots.length) {
      worktreesByRoot = {};
      return;
    }
    let cancelled = false;
    Promise.all(roots.map((root) => invoke("git_worktrees", { root, host: h }).then((list) => [root, Array.isArray(list) ? list : []]).catch(() => [root, []])))
      .then((entries) => {
        if (!cancelled) worktreesByRoot = Object.fromEntries(entries);
      });
    return () => { cancelled = true; };
  });

  function chooseRepo(root) {
    repoMenuOpen = false;
    onSelectRepo(root);
  }

  function addWorktree(path) {
    repoMenuOpen = false;
    onAddRepo(path);
  }

  function compareCommits(base, head) {
    model.compare.root = status?.root ?? "";
    model.compare.base = base.hash;
    model.compare.head = head.hash;
    model.compare.threeDot = false;
    model.compare.pr = null;
    model.tab = "compare";
  }

  function comparePr(pr) {
    Object.assign(model.compare, prCompareModel(pr), { root: status?.root ?? "" });
    model.tab = "compare";
  }
</script>

<div class="panel">
  {#if followHint}<p class="follow-hint">{followHint}</p>{/if}
  {#if showRepoBar && status}
    <div class="repo-bar">
      <button class="repo-trigger" title={status.root} onclick={() => (repoMenuOpen = !repoMenuOpen)}>
        <span class="repo-name">{repoLabel(status.root, spaceCwd)}</span>
        {#if status.worktree}<span class="wt-chip">worktree</span>{/if}
        {#if status.entries.length}<span class="repo-count">{status.entries.length}</span>{/if}
        <Icon name="chevronDown" size={13} />
      </button>
      {#if addedSet.has(status.root)}
        <button class="repo-remove" title={t("Quitar repositorio del espacio")} onclick={() => { repoMenuOpen = false; onRemoveRepo(status.root); }}>
          <Icon name="close" size={13} />
        </button>
      {/if}
      {#if repoMenuOpen}
        <div class="repo-menu">
          {#each repoGroups as group (group.status.root)}
            {@const s = group.status}
            <div class="repo-item" class:active={s.root === status.root} role="button" tabindex="-1" title={s.root} onclick={() => chooseRepo(s.root)} onkeydown={() => {}}>
              <span class="repo-item-main">
                <span class="repo-item-name">{repoLabel(s.root, spaceCwd)}</span>
                <span class="repo-item-branch">{s.branch ?? t("HEAD separado")}</span>
              </span>
              {#if s.worktree}<span class="wt-chip">worktree</span>{/if}
              {#if s.entries.length}<span class="repo-count">{s.entries.length}</span>{/if}
              {#if addedSet.has(s.root)}
                <button class="item-rm" title={t("Quitar repositorio del espacio")} onclick={(e) => { e.stopPropagation(); repoMenuOpen = false; onRemoveRepo(s.root); }}>
                  <Icon name="close" size={12} />
                </button>
              {/if}
            </div>
            {#if group.children.length}
              <div class="wt-children">
                {#each group.children as child (child.wt.path)}
                  {#if child.kind === "added"}
                    {@const cs = child.status}
                    <div class="repo-item wt-item" class:active={cs.root === status.root} role="button" tabindex="-1" title={cs.root} onclick={() => chooseRepo(cs.root)} onkeydown={() => {}}>
                      <span class="repo-item-main">
                        <span class="repo-item-name">{repoLabel(cs.root, spaceCwd)}</span>
                        <span class="repo-item-branch">{cs.branch ?? t("HEAD separado")}</span>
                      </span>
                      <span class="wt-chip">worktree</span>
                      {#if cs.entries.length}<span class="repo-count">{cs.entries.length}</span>{/if}
                      {#if addedSet.has(cs.root)}
                        <button class="item-rm" title={t("Quitar repositorio del espacio")} onclick={(e) => { e.stopPropagation(); repoMenuOpen = false; onRemoveRepo(cs.root); }}>
                          <Icon name="close" size={12} />
                        </button>
                      {/if}
                    </div>
                  {:else}
                    <div class="repo-item wt-item wt-avail" role="button" tabindex="-1" title={`${t("Agregar worktree al espacio")}: ${child.wt.path}`} onclick={() => addWorktree(child.wt.path)} onkeydown={() => {}}>
                      <span class="repo-item-main">
                        <span class="repo-item-name">{repoLabel(child.wt.path, spaceCwd)}</span>
                        <span class="repo-item-branch">{child.wt.branch ?? t("HEAD separado")}</span>
                      </span>
                      <span class="wt-chip">worktree</span>
                      <Icon name="plus" size={13} />
                    </div>
                  {/if}
                {/each}
              </div>
            {/if}
          {/each}
        </div>
      {/if}
    </div>
  {/if}
  {#if status}
    <nav class="tabs">
      {#each TABS as [id, label]}
        <button class:on={model.tab === id} onclick={() => (model.tab = id)}>
          {label}
          {#if id === "prs" && !gh}<span class="nogh">no gh</span>{/if}
        </button>
      {/each}
    </nav>
  {/if}
  {#if !status || model.tab === "changes"}
    <GitView {status} {remoteHost} {model} {iconsReady} {scanDepth} {scanning} {onScanRepos} {onOpenDiff} {onOpenFile} {onRefresh} {onNotice} {onConfirm} />
  {:else if model.tab === "compare"}
    <CompareView root={status.root} {remoteHost} currentBranch={status.branch} model={model.compare} {gitTick} {iconsReady} {onOpenCompareFile} {onOpenCompareMultiDiff} {onOpenPrMultiDiff} />
  {:else if model.tab === "stash"}
    <StashView root={status.root} {remoteHost} {gitTick} {onNotice} {onConfirm} onChanged={onRefresh} />
  {:else if model.tab === "history"}
    <HistoryView root={status.root} {remoteHost} model={model.history} {gitTick} {iconsReady} {onOpenCommitFile} onCompareCommits={compareCommits} {onNotice} />
  {:else}
    <PrView root={status.root} {remoteHost} model={model.prs} {iconsReady} {onOpenPrFile} {onOpenPrMultiDiff} onComparePr={comparePr} {onNotice} onChanged={onRefresh} onGh={(ok) => (gh = ok)} />
  {/if}
</div>

<style>
  .panel { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .follow-hint { margin: 0 10px 6px; font-size: 11px; color: var(--fg-muted); }
  .repo-bar { position: relative; display: flex; align-items: center; gap: 4px; margin: 0 10px 6px; }
  .repo-trigger { flex: 1; min-width: 0; height: 26px; display: flex; align-items: center; gap: 6px; padding: 0 8px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); color: var(--fg); cursor: pointer; font: inherit; font-size: 12px; transition: background var(--ease), border-color var(--ease); }
  .repo-trigger:hover { background: var(--bg-hover); border-color: var(--line-focus); }
  .repo-name { flex: 1; min-width: 0; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .repo-remove { width: 26px; height: 26px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-ctl); color: var(--fg-muted); cursor: pointer; }
  .repo-remove:hover { background: var(--bg-hover); color: var(--fg); }
  .repo-count { font-size: 10px; padding: 0 5px; border-radius: 8px; background: var(--bg-selected); color: var(--fg-muted); font-variant-numeric: tabular-nums; }
  .wt-chip { font-size: 9px; padding: 1px 4px; border-radius: var(--radius-chip); border: 1px solid var(--line-focus); color: var(--fg-muted); flex-shrink: 0; }
  .repo-menu { position: absolute; top: 100%; left: 0; right: 0; margin-top: 4px; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-ctl); box-shadow: var(--shadow-pop); padding: 4px; display: flex; flex-direction: column; gap: 2px; z-index: 6; max-height: 260px; overflow-y: auto; }
  .wt-children { margin-left: 10px; padding-left: 8px; border-left: 1px solid var(--line); display: flex; flex-direction: column; gap: 2px; }
  .wt-avail { color: var(--fg-muted); }
  .wt-avail:hover { color: var(--fg); }
  .repo-item { display: flex; align-items: center; gap: 6px; padding: 4px 6px; border-radius: var(--radius-chip); cursor: pointer; font-size: 12px; color: var(--fg); }
  .repo-item:hover { background: var(--bg-hover); }
  .repo-item.active { background: var(--bg-selected); }
  .repo-item-main { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .repo-item-name { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .repo-item-branch { font-size: 10px; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .item-rm { width: 20px; height: 20px; display: grid; place-items: center; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-muted); cursor: pointer; }
  .item-rm:hover { background: var(--bg-hover); color: var(--fg); }
  .tabs { display: flex; gap: 2px; margin: 0 10px 8px; padding: 2px; border-radius: var(--radius-ctl); background: var(--bg-app); }
  .tabs button { flex: 1; height: 24px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 11px; padding: 0; white-space: nowrap; transition: background var(--ease), color var(--ease); }
  .tabs button:hover { color: var(--fg); }
  .tabs button.on { color: var(--fg); background: var(--bg-selected); }
  .nogh { font-size: 9px; padding: 0 3px; border-radius: var(--radius-ctl); border: 1px solid var(--warning); color: var(--warning); margin-left: 2px; }
</style>
