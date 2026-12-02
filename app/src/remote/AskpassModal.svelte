<script>
  import { invoke } from "@tauri-apps/api/core";
  import { t } from "@/lib/i18n.js";

  let { request, onClose = () => {} } = $props();
  let value = $state("");
  let inputEl = $state();

  $effect(() => {
    if (request && !request.confirm) {
      value = "";
      setTimeout(() => inputEl?.focus(), 0);
    }
  });

  function submit(answer) {
    invoke("ssh_askpass_reply", { id: request.id, answer });
    onClose();
  }

  function onKeyDown(e) {
    if (e.key === "Escape") {
      e.preventDefault();
      submit(null);
    } else if (e.key === "Enter" && !request.confirm) {
      e.preventDefault();
      submit(value);
    }
  }
</script>

{#if request}
  <div class="backdrop" role="dialog" aria-modal="true" onkeydown={onKeyDown}>
    <div class="card">
      <h3>{request.confirm ? t("Verificación de host SSH") : t("Autenticación SSH")}</h3>
      <p class="prompt">{request.prompt}</p>
      {#if !request.confirm}
        <input
          bind:this={inputEl}
          bind:value
          type={request.secret ? "password" : "text"}
          placeholder={t("Contraseña o frase de paso")}
          autocomplete="off"
        />
      {/if}
      <div class="actions">
        <button class="ghost" onclick={() => submit(null)}>{t("Cancelar")}</button>
        {#if request.confirm}
          <button class="primary" onclick={() => submit("yes")}>{t("Confiar y continuar")}</button>
        {:else}
          <button class="primary" onclick={() => submit(value)}>{t("Enviar")}</button>
        {/if}
      </div>
    </div>
  </div>
{/if}

<style>
  .backdrop { position: fixed; inset: 0; background: rgba(0, 0, 0, 0.55); display: flex; align-items: center; justify-content: center; z-index: 1200; }
  .card { width: min(460px, 92vw); background: var(--bg-panel); border: 1px solid var(--border); border-radius: var(--radius-lg, 12px); padding: 18px; box-shadow: var(--shadow-lg); display: flex; flex-direction: column; gap: 12px; }
  h3 { margin: 0; font-size: 14px; font-weight: 600; color: var(--fg); }
  .prompt { margin: 0; font-family: var(--font-mono); font-size: 12px; color: var(--fg-muted); white-space: pre-wrap; word-break: break-word; }
  input { background: var(--bg-input, var(--bg)); border: 1px solid var(--border); border-radius: var(--radius-sm, 6px); padding: 8px 10px; color: var(--fg); font-family: var(--font-mono); font-size: 13px; }
  input:focus { outline: none; border-color: var(--accent); }
  .actions { display: flex; justify-content: flex-end; gap: 8px; }
  button { padding: 6px 12px; border-radius: var(--radius-sm, 6px); font-size: 12px; cursor: pointer; border: 1px solid var(--border); }
  .ghost { background: transparent; color: var(--fg-muted); }
  .ghost:hover { background: var(--bg-hover); color: var(--fg); }
  .primary { background: var(--accent); color: var(--bg); border-color: var(--accent); font-weight: 600; }
</style>
