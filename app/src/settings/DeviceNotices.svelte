<script>
  // Whether the notices of the agents reach this browser, also with capy closed (D76).
  import { invoke } from "@/lib/ipc.js";
  import { disablePush, enablePush, pushObstacle } from "@/lib/push.js";
  import { t } from "@/lib/i18n.js";

  let { device, onChange } = $props();

  const obstacle = pushObstacle();
  let isBusy = $state(false);
  let message = $state("");
  let isError = $state(false);

  async function run(change, done = "") {
    if (isBusy) return;
    [isBusy, message, isError] = [true, "", false];
    try {
      await change();
      message = done;
    } catch (e) {
      [message, isError] = [String(e?.message ?? e), true];
    }
    isBusy = false;
    onChange();
  }

  const setNotices = () => run(() => (device.notices ? disablePush() : enablePush()));
  const setAgents = () => run(() => enablePush({ agents: !device.agentNotices }));
  const test = () => run(() => invoke("web_push_test", { title: t("Los avisos de capy llegan a este dispositivo") }), t("Aviso enviado: debería aparecer en unos segundos."));
</script>

{#snippet option(label, isOn, onToggle, disabled)}
  <label>
    <span>{label}</span>
    <button class="toggle" class:on={isOn} role="switch" aria-checked={isOn} aria-label={label} disabled={disabled || isBusy} onclick={onToggle}><span></span></button>
  </label>
{/snippet}

<div class="notices">
  {@render option(t("Recibir avisos en este dispositivo"), device.notices, setNotices, Boolean(obstacle) && !device.notices)}
  {#if obstacle}<p>{obstacle}</p>{/if}
  {#if device.notices}
    {@render option(t("También cuando un agente termina o te espera"), device.agentNotices, setAgents, Boolean(obstacle))}
    <button class="test" disabled={isBusy} onclick={test}>{t("Probar")}</button>
  {/if}
  {#if message}<p class:error={isError} role={isError ? "alert" : "status"}>{message}</p>{/if}
</div>

<style>
  .notices { display: flex; flex-direction: column; align-items: flex-start; gap: 8px; padding: 10px 14px; border-bottom: 1px solid var(--line); }
  label { display: flex; align-items: center; justify-content: space-between; gap: 12px; width: 100%; }
  p { margin: 0; color: var(--fg-muted); font-size: 12px; }
  .error { color: var(--danger); }
  .toggle { position: relative; flex-shrink: 0; width: 34px; height: 18px; padding: 0; border: 0; border-radius: 9px; background: var(--bg-selected); cursor: pointer; }
  .toggle span { position: absolute; top: 2px; left: 2px; width: 14px; height: 14px; border-radius: 50%; background: var(--fg-muted); transition: left 100ms; }
  .toggle.on { background: var(--accent); }
  .toggle.on span { left: 18px; background: var(--accent-fg); }
  .test { min-height: 28px; padding: 0 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: none; color: var(--fg); font: inherit; cursor: pointer; }
  .test:hover { background: var(--bg-hover); }
  button:disabled { opacity: 0.5; cursor: default; }
  button:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  :global(html.web-touch) label { min-height: 40px; }
  :global(html.web-touch) .test { min-height: 40px; }
</style>
