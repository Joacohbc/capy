<script>
  // Over the top of the panels while the page has no connection with capy-web.
  import { t } from "@/lib/i18n.js";

  let { state, onReload } = $props();
  const text = $derived(
    { offline: t("Sin red. Lo que escribas en las terminales no llega."), lost: t("Sin conexión con capy. Reconectando…"), "signed-out": t("Terminó la sesión de Cloudflare Access."), stale: t("capy-web se reinició y hay cambios sin copia. Guárdalos y recarga.") }[state],
  );
</script>

<!-- Without height of its own: the terminals must not change their size for it. -->
<div class="place" role="status">
  {#if state}
    <div class="bar">
      <span>{text}</span>
      {#if state === "signed-out" || state === "stale"}<button onclick={onReload}>{state === "stale" ? t("Recargar") : t("Iniciar sesión")}</button>{/if}
    </div>
  {/if}
</div>

<style>
  .place { position: relative; z-index: 30; height: 0; }
  .bar { position: absolute; top: 4px; left: 50%; transform: translateX(-50%); display: flex; align-items: center; gap: 10px; width: max-content; max-width: calc(100% - 24px); box-sizing: border-box; padding: 6px 12px; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--warning); border-radius: var(--radius-ctl); box-shadow: var(--shadow-pop); }
  button { flex: none; padding: 5px 10px; border: 0; border-radius: var(--radius-ctl); background: var(--accent); color: var(--accent-fg); font: inherit; font-weight: 600; cursor: pointer; }
  @media (pointer: coarse) { button { min-height: 40px; } }
</style>
