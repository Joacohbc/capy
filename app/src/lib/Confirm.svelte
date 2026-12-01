<script>
  // Red confirmation for destructive actions; Esc or clicking outside cancels.
  import { onMount } from "svelte";
  import { t } from "@/lib/i18n.js";

  let { message, detail = "", action = t("Confirmar"), secondary = null, onConfirm, onCancel } = $props();
  let button;

  onMount(() => button.focus());

  function onKeyDown(e) {
    if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); onCancel(); }
  }
</script>

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="backdrop" onmousedown={onCancel} onkeydown={onKeyDown}>
  <div class="dialog" role="alertdialog" aria-modal="true" tabindex="-1" onmousedown={(e) => e.stopPropagation()}>
    <p class="message">{message}</p>
    {#if detail}<p class="detail">{detail}</p>{/if}
    <div class="actions">
      <button class="cancel" onclick={onCancel}>{t("Cancelar")} <kbd>Esc</kbd></button>
      {#if secondary}<button class="secondary" onclick={secondary.run}>{secondary.label}</button>{/if}
      <button class="danger" bind:this={button} onclick={onConfirm}>{action}</button>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.45); }
  .dialog { position: absolute; left: 50%; top: 28%; transform: translateX(-50%); width: min(440px, calc(100% - 32px)); background: var(--bg-raised); border: 1px solid var(--line); border-radius: 10px; padding: 16px 18px; box-shadow: var(--shadow-pop); }
  .message { margin: 0 0 6px; font-weight: 600; }
  .detail { margin: 0 0 10px; color: var(--fg-muted); white-space: pre-wrap; word-break: break-word; max-height: 160px; overflow: auto; font-family: var(--font-mono); font-size: 12px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 10px; }
  button { height: 30px; border-radius: var(--radius-ctl); padding: 0 14px; cursor: pointer; border: 1px solid var(--line); background: var(--bg-selected); color: var(--fg); font: inherit; transition: background var(--ease), filter var(--ease); }
  button:hover { background: var(--bg-hover); filter: brightness(1.1); }
  .secondary { background: var(--accent); border-color: transparent; color: var(--accent-fg); }
  .danger { background: color-mix(in srgb, var(--danger) 85%, black); border-color: transparent; color: #fff; font-weight: 600; }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
</style>
