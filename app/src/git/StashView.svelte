<script>
  import { untrack } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { relativeTime } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  let { root, remoteHost = null, gitTick = 0, onNotice, onConfirm, onChanged } = $props();

  let stashes = $state([]);
  let message = $state("");
  let busy = $state(false);
  const refresh = $derived(gitTick);

  async function load() {
    stashes = await invoke("git_stash_list", { root, host: remoteHost }).catch((e) => { onNotice(String(e)); return []; });
  }

  async function act(fn) {
    busy = true;
    try {
      await fn();
    } catch (e) {
      onNotice(String(e));
    } finally {
      busy = false;
      onChanged();
      load();
    }
  }

  const push = (mode) => act(async () => { await invoke("git_stash_push", { root, mode, message, host: remoteHost }); message = ""; });
  const apply = (s, action) => act(() => invoke("git_stash_action", { root, index: s.index, action, host: remoteHost }));

  function drop(s) {
    onConfirm({ message: t("¿Borrar stash@{{n}}?", { n: s.index }), detail: s.message, action: t("Borrar stash"), run: () => apply(s, "drop") });
  }

  function clear() {
    onConfirm({ message: t("¿Borrar los {n} stashes?", { n: stashes.length }), detail: t("Esta acción no se puede deshacer."), action: t("Borrar todos"), run: () => act(() => invoke("git_stash_clear", { root, host: remoteHost })) });
  }

  $effect(() => {
    void refresh;
    untrack(load);
  });
</script>

<div class="stash">
  <div class="form">
    <div class="input-row">
      <input bind:value={message} placeholder={t("Mensaje del stash (opcional)")} spellcheck="false" />
      <button class="refresh" disabled={busy} title={t("Actualizar")} onclick={load}><Icon name="refresh" size={14} /></button>
    </div>
    <div class="buttons">
      <button disabled={busy} title="git stash -u" onclick={() => push("all")}>{t("Todo")}</button>
      <button disabled={busy} title={t("git stash (sin archivos nuevos)")} onclick={() => push("tracked")}>{t("Solo versionados")}</button>
      <button disabled={busy} title="git stash --staged" onclick={() => push("staged")}>{t("Solo staged")}</button>
    </div>
  </div>
  <div class="list">
    {#each stashes as s (s.index)}
      <div class="row">
        <div class="text">
          <span class="msg" title={s.message}>{s.message}</span>
          <span class="meta">stash@{"{"}{s.index}{"}"} · {relativeTime(s.time)}</span>
        </div>
        <span class="tools">
          <button disabled={busy} title={t("Aplicar (conservar)")} onclick={() => apply(s, "apply")}>{t("Aplicar")}</button>
          <button disabled={busy} title={t("Aplicar y borrar")} onclick={() => apply(s, "pop")}>Pop</button>
          <button class="danger" disabled={busy} title={t("Borrar")} aria-label={t("Borrar")} onclick={() => drop(s)}><Icon name="trash" size={13} /></button>
        </span>
      </div>
    {:else}
      <p class="empty">{t("No hay stashes.")}</p>
    {/each}
  </div>
  {#if stashes.length > 1}
    <button class="clear danger" disabled={busy} onclick={clear}>{t("Borrar todos los stashes")}</button>
  {/if}
</div>

<style>
  .stash { flex: 1; min-height: 0; display: flex; flex-direction: column; }
  .form { padding: 0 8px 8px; display: flex; flex-direction: column; gap: 6px; }
  .input-row { display: flex; align-items: center; gap: 4px; }
  .input-row input { flex: 1; min-width: 0; }
  .refresh { display: grid; place-items: center; width: 26px; height: 26px; padding: 0; flex-shrink: 0; }
  input { background: var(--bg-input, var(--bg)); color: var(--fg); border: 1px solid var(--border); border-radius: var(--radius-ctl); padding: 3px 6px; font: inherit; outline: none; }
  input:focus { border-color: var(--accent); }
  .buttons { display: flex; gap: 4px; }
  .buttons button { flex: 1; background: var(--bg-selected); color: var(--fg); padding: 3px 4px; font-size: 11px; }
  button { background: none; border: 1px solid transparent; color: var(--fg-muted); cursor: pointer; border-radius: var(--radius-ctl); font: inherit; font-size: 11px; padding: 1px 6px; }
  button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  button.danger:hover:not(:disabled) { color: var(--danger); border-color: var(--danger); }
  button:disabled { opacity: 0.5; cursor: default; }
  .list { flex: 1; min-height: 0; overflow-y: auto; }
  .row { display: flex; align-items: center; gap: 6px; padding: 4px 8px; }
  .row:hover { background: var(--bg-hover); }
  .text { flex: 1; min-width: 0; display: flex; flex-direction: column; }
  .msg { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .meta { font-size: 10px; color: var(--fg-muted); }
  .tools { display: flex; gap: 2px; visibility: hidden; }
  .row:hover .tools { visibility: visible; }
  .empty { color: var(--fg-muted); padding: 8px 12px; margin: 0; font-size: 12px; }
  .clear { margin: 6px 8px; }
</style>
