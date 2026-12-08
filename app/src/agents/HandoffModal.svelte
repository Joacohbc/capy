<script>
  import { onMount, tick } from "svelte";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { t, tn } from "@/lib/i18n.js";
  import { cleanConversationId } from "@/agents/recovery.js";
  import { handoffPlan, handoffTargets, packageLine } from "@/agents/handoff.js";

  /** `from`: `{ spaceId, host, cwd, agent, sessionId }` of the focused terminal. */
  let { from, spaces = [], onDone = () => {}, onClose = () => {} } = $props();

  const LISTED = 8;
  const targets = $derived(handoffTargets(spaces, from));
  let targetId = $state(null);
  const target = $derived(targets.find((s) => s.id === targetId) ?? null);
  let summary = $state(null);
  let conversationId = $state("");
  let note = $state("");
  let withPatch = $state(false);
  let busy = $state(false);
  // Until the summary and the saved conversation arrive: resuming earlier would drop the id.
  let loading = $state(true);
  let error = $state("");
  let conversationEl = $state();

  const plan = $derived(target ? handoffPlan({ agent: from.agent, conversationId, fromHost: from.host, toHost: target.host }) : null);

  onMount(async () => {
    targetId = targets[0]?.id ?? null;
    // Take the keyboard from the agent's terminal, which the closing palette just refocused:
    // otherwise Escape and every key would reach the agent.
    await tick();
    setTimeout(() => conversationEl?.focus());
    const [s, saved] = await Promise.all([
      invoke("handoff_summary", { host: from.host, cwd: from.cwd }).catch((e) => ((error = String(e)), null)),
      invoke("term_saved_session", { host: from.host, id: from.sessionId }).catch(() => null),
    ]);
    summary = s;
    conversationId = cleanConversationId(saved?.conversation_id) ?? "";
    loading = false;
  });

  async function confirm() {
    if (!target || !plan || busy) return;
    busy = true;
    error = "";
    try {
      if (plan.mode === "resume") return onDone(target, plan.line);
      const exported = await invoke("handoff_export", {
        from: from.host,
        to: target.host,
        cwd: from.cwd,
        agent: from.agent,
        conversationId: cleanConversationId(conversationId),
        patch: withPatch,
        note,
      });
      const line = packageLine(from.agent, exported.mdPath, t("Lee {path} y continúa el trabajo que describe.", { path: exported.mdPath }));
      if (!line) {
        error = t("El paquete se escribió en un lugar inesperado: {path}", { path: exported.mdPath });
        return;
      }
      onDone(target, line);
    } catch (e) {
      error = String(e);
    } finally {
      busy = false;
    }
  }

  function onKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      onClose();
    }
  }
</script>

<div class="backdrop" role="dialog" aria-modal="true" tabindex="-1" onkeydown={onKeyDown}>
  <div class="card">
    <header>
      <h3>{t("Continuar en otro Space")}</h3>
      <button class="icon-btn" title={t("Cerrar")} onclick={onClose}><Icon name="close" size={14} /></button>
    </header>

    <div class="section">
      <div class="label">{t("Origen")}</div>
      <p class="main">{from.agent} · {from.host ?? t("este equipo")}</p>
      <p class="sub">{from.cwd}</p>
      <label class="field">
        <span>{t("Conversación")}</span>
        <input bind:this={conversationEl} bind:value={conversationId} placeholder={t("la más reciente de la carpeta")} spellcheck="false" />
      </label>
      {#if loading}
        <p class="sub">{t("Cargando…")}</p>
      {:else if summary?.root}
        <p class="sub">
          <span class="nowrap">{t("Rama {branch}", { branch: summary.branch ?? t("(HEAD separado)") })}</span>
          · <span class="nowrap">{tn(summary.dirtyTotal, "1 archivo sin commitear", "{n} archivos sin commitear")}</span>
          · <span class="nowrap">{tn(summary.unpushed.length, "1 commit sin pushear", "{n} commits sin pushear")}</span>
        </p>
        {#if summary.dirty.length}
          <ul class="files">
            {#each summary.dirty.slice(0, LISTED) as path (path)}<li>{path}</li>{/each}
            {#if summary.dirtyTotal > LISTED}<li class="more">{t("… y {n} más", { n: summary.dirtyTotal - LISTED })}</li>{/if}
          </ul>
        {/if}
      {:else if summary}
        <p class="sub">{t("No es un repositorio git.")}</p>
      {/if}
    </div>

    <div class="section">
      <div class="label">{t("Destino")}</div>
      {#if targets.length}
        <div class="list">
          {#each targets as s (s.id)}
            <button class="item" class:selected={s.id === targetId} onclick={() => (targetId = s.id)}>
              <span class="name">{s.name}</span>
              <span class="sub ellipsis" title={s.cwd}>{s.host ?? t("este equipo")} · {s.cwd}</span>
            </button>
          {/each}
        </div>
      {:else}
        <p class="sub">{t("No hay otro Space. Crea uno primero.")}</p>
      {/if}
    </div>

    {#if plan?.mode === "resume"}
      <p class="hint">{t("Mismo equipo: se abre una terminal en el destino con el comando para reanudar la conversación, sin ejecutarlo. Cierra el agente del origen antes de reanudar.")}</p>
      <code>{plan.line}</code>
    {:else if plan?.mode === "package"}
      {#if plan.reason === "noResume"}
        <p class="hint">{t("Este agente no sabe reanudar una conversación: se escribe un paquete de contexto (rama, cambios, commits y tu nota) en /tmp/capy-prompts y se deja escrito el comando para el agente, sin ejecutarlo.")}</p>
      {:else}
        <p class="hint">{t("Otro equipo: la conversación no viaja. Se escribe un paquete de contexto (rama, cambios, commits y tu nota) en /tmp/capy-prompts del destino y se escribe el comando para el agente, sin ejecutarlo.")}</p>
      {/if}
      <label class="field">
        <span>{t("Nota para el agente")}</span>
        <textarea bind:value={note} rows="3" placeholder={t("Qué falta hacer")}></textarea>
      </label>
      {#if summary?.dirtyTotal > 0}
        <label class="check">
          <input type="checkbox" bind:checked={withPatch} />
          <span>{t("Incluir un patch de los cambios sin commitear")}</span>
        </label>
        {#if withPatch}<p class="warn">{t("El patch puede contener secretos: queda en /tmp/capy-prompts del destino, solo legible por tu usuario.")}</p>{/if}
      {/if}
      {#if summary?.unpushed.length}<p class="warn">{t("Los commits sin pushear solo existen en el origen: haz push allí y pull en el destino.")}</p>{/if}
    {/if}

    {#if error}<p class="error">{error}</p>{/if}

    <div class="actions">
      <button class="ghost" onclick={onClose}>{t("Cancelar")}</button>
      <button class="primary" disabled={!plan || busy || loading} onclick={confirm}>{busy ? t("Continuando…") : t("Continuar")}</button>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; background: rgb(0 0 0 / 0.45); display: flex; align-items: center; justify-content: center; z-index: 1100; }
  .card { width: min(560px, 92vw); max-height: 86vh; overflow-y: auto; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 14px 16px; box-shadow: var(--shadow-pop); display: flex; flex-direction: column; gap: 12px; }
  header { display: flex; align-items: center; justify-content: space-between; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .icon-btn { background: none; border: 0; color: var(--fg-muted); cursor: pointer; padding: 4px; border-radius: var(--radius-ctl); transition: background var(--ease), color var(--ease); }
  .icon-btn:hover { background: var(--bg-hover); color: var(--fg); }
  .section { display: flex; flex-direction: column; gap: 4px; }
  .label { font-size: 11px; font-weight: 600; color: var(--fg-muted); text-transform: uppercase; letter-spacing: 0.04em; }
  .main { margin: 0; font-family: var(--font-ui); font-size: 12.5px; color: var(--fg); }
  .name { flex: none; white-space: nowrap; font-family: var(--font-ui); font-size: 12.5px; }
  .sub { margin: 0; font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); }
  .ellipsis { min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .nowrap { white-space: nowrap; }
  .files { margin: 2px 0 0; padding-left: 16px; font-family: var(--font-mono); font-size: 11px; color: var(--fg-muted); }
  .more { list-style: none; }
  .field { display: flex; flex-direction: column; gap: 3px; font-size: 11px; color: var(--fg-muted); }
  input:not([type="checkbox"]), textarea { background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 6px 9px; color: var(--fg); font-family: var(--font-mono); font-size: 12px; resize: vertical; }
  input:not([type="checkbox"]):focus, textarea:focus { outline: none; border-color: var(--accent); }
  .check { display: flex; align-items: center; gap: 6px; font-size: 12px; color: var(--fg); }
  .check input { accent-color: var(--accent); margin: 0; }
  .list { display: flex; flex-direction: column; gap: 2px; max-height: 180px; overflow-y: auto; }
  .item { display: flex; justify-content: space-between; align-items: center; gap: 8px; padding: 6px 8px; border: 1px solid transparent; border-radius: var(--radius-ctl); background: transparent; color: var(--fg); cursor: pointer; text-align: left; transition: background var(--ease); }
  .item:hover { background: var(--bg-hover); }
  .item.selected { border-color: var(--accent); background: var(--bg-selected); }
  .hint { margin: 0; font-size: 12px; color: var(--fg-muted); line-height: 1.4; }
  code { font-family: var(--font-mono); font-size: 12px; color: var(--fg); background: var(--bg-app); border: 1px solid var(--line); border-radius: var(--radius-ctl); padding: 6px 8px; }
  .error { margin: 0; font-size: 12px; color: var(--danger); }
  .warn { margin: 0; font-size: 12px; color: var(--warning); line-height: 1.4; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  button { padding: 6px 12px; border-radius: var(--radius-ctl); font-size: 12px; cursor: pointer; border: 1px solid var(--line); transition: background var(--ease), color var(--ease); }
  .ghost { background: transparent; color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .primary { background: var(--accent); color: var(--accent-fg); border-color: var(--accent); font-weight: 600; }
  .primary:disabled { opacity: 0.5; cursor: default; }
</style>
