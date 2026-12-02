<script>
  import { onMount } from "svelte";
  import { invoke } from "@tauri-apps/api/core";
  import GitView from "@/git/GitView.svelte";
  import StashView from "@/git/StashView.svelte";
  import HistoryView from "@/git/HistoryView.svelte";
  import PrView from "@/git/PrView.svelte";
  import { t } from "@/lib/i18n.js";

  let { status, remoteHost = null, model, gitTick = 0, iconsReady = false, onOpenDiff, onOpenCommitFile, onOpenFile, onRefresh, onNotice, onConfirm } = $props();

  let gh = $state(true);

  const TABS = [["changes", t("Cambios")], ["stash", "Stash"], ["history", t("Historial")], ["prs", "PRs"]];

  $effect(() => {
    const h = remoteHost;
    invoke("gh_available_cmd", { host: h }).then((ok) => (gh = ok)).catch(() => {});
  });
</script>

<div class="panel">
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
    <GitView {status} {remoteHost} {model} {iconsReady} {onOpenDiff} {onOpenFile} {onRefresh} {onNotice} {onConfirm} />
  {:else if model.tab === "stash"}
    <StashView root={status.root} {remoteHost} {gitTick} {onNotice} {onConfirm} onChanged={onRefresh} />
  {:else if model.tab === "history"}
    <HistoryView root={status.root} {remoteHost} model={model.history} {gitTick} {iconsReady} {onOpenCommitFile} {onNotice} />
  {:else}
    <PrView root={status.root} {remoteHost} model={model.prs} {onNotice} onChanged={onRefresh} onGh={(ok) => (gh = ok)} />
  {/if}
</div>

<style>
  .panel { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .tabs { display: flex; gap: 2px; margin: 0 10px 8px; padding: 2px; border-radius: var(--radius-ctl); background: var(--bg-app); }
  .tabs button { flex: 1; height: 24px; background: none; border: 0; border-radius: var(--radius-chip); color: var(--fg-muted); cursor: pointer; font: inherit; font-size: 11px; padding: 0; white-space: nowrap; transition: background var(--ease), color var(--ease); }
  .tabs button:hover { color: var(--fg); }
  .tabs button.on { color: var(--fg); background: var(--bg-selected); }
  .nogh { font-size: 9px; padding: 0 3px; border-radius: var(--radius-ctl); border: 1px solid var(--warning); color: var(--warning); margin-left: 2px; }
</style>
