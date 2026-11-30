<script>
  // Red confirmation for destructive actions; Esc or clicking outside cancels.
  import { onMount } from "svelte";

  let { message, detail = "", action = "Confirmar", secondary = null, onConfirm, onCancel } = $props();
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
      <button class="cancel" onclick={onCancel}>Cancelar <kbd>Esc</kbd></button>
      {#if secondary}<button class="secondary" onclick={secondary.run}>{secondary.label}</button>{/if}
      <button class="danger" bind:this={button} onclick={onConfirm}>{action}</button>
    </div>
  </div>
</div>

<style>
  .backdrop { position: fixed; inset: 0; z-index: 70; background: rgb(0 0 0 / 0.35); }
  .dialog { position: absolute; left: 50%; top: 28%; transform: translateX(-50%); width: min(440px, calc(100% - 32px)); background: var(--bg-elevated); border: 1px solid var(--danger); border-radius: 6px; padding: 14px 16px; box-shadow: 0 12px 32px rgb(0 0 0 / 0.5); }
  .message { margin: 0 0 6px; font-weight: 600; }
  .detail { margin: 0 0 10px; color: var(--fg-muted); white-space: pre-wrap; word-break: break-word; max-height: 160px; overflow: auto; font-family: var(--font-mono); font-size: 12px; }
  .actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 10px; }
  button { border-radius: 4px; padding: 4px 12px; cursor: pointer; border: 1px solid var(--border); background: var(--bg-active); }
  .secondary { background: var(--accent); border-color: var(--accent); color: var(--accent-fg); }
  .danger { background: var(--danger); border-color: var(--danger); color: #fff; font-weight: 600; }
  kbd { font-family: var(--font-mono); font-size: 11px; opacity: 0.7; }
</style>
