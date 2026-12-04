<script>
  import { splitRatio } from "@/git/model.js";
  import { t } from "@/lib/i18n.js";

  /**
   * Draggable divider for a side-by-side `MergeView`. `sides` are the two `.cm-mergeViewEditor`
   * wrappers; the handle's parent must be positioned and contain them. `ratio` is the share of the
   * original side; dragging reports a new one through `onRatio`.
   */
  let { sides = null, ratio = 0.5, onRatio = () => {}, onDone = () => {} } = $props();

  let el = $state(null);
  let left = $state(null);

  function apply() {
    if (!sides || !el?.parentElement) {
      left = null;
      return;
    }
    const [a, b] = sides;
    a.style.flex = `${ratio} 1 0`;
    b.style.flex = `${1 - ratio} 1 0`;
    a.style.minWidth = b.style.minWidth = "0";
    left = a.getBoundingClientRect().right - el.parentElement.getBoundingClientRect().left + el.parentElement.scrollLeft;
  }

  $effect(() => {
    void ratio;
    void sides;
    void el;
    apply();
  });

  $effect(() => {
    const row = sides?.[0]?.parentElement;
    if (!row) return;
    const observer = new ResizeObserver(() => apply());
    observer.observe(row);
    return () => observer.disconnect();
  });

  function start(e) {
    if (!sides) return;
    e.preventDefault();
    const handle = e.currentTarget;
    handle.setPointerCapture(e.pointerId);
    const move = (ev) => {
      const rect = sides[0].parentElement.getBoundingClientRect();
      onRatio(splitRatio(ev.clientX - rect.left, rect.width));
    };
    const up = () => {
      handle.removeEventListener("pointermove", move);
      handle.removeEventListener("pointerup", up);
      handle.removeEventListener("pointercancel", up);
      onDone();
    };
    handle.addEventListener("pointermove", move);
    handle.addEventListener("pointerup", up);
    handle.addEventListener("pointercancel", up);
  }
</script>

{#if sides}
  <div
    bind:this={el}
    class="split-handle"
    class:hidden={left == null}
    style="left:{left ?? 0}px"
    role="separator"
    aria-orientation="vertical"
    title={t("Arrastra para cambiar el ancho; doble clic para centrar")}
    onpointerdown={start}
    ondblclick={() => { onRatio(0.5); onDone(); }}
  ></div>
{/if}

<style>
  .split-handle { position: absolute; top: 0; bottom: 0; width: 7px; margin-left: -4px; cursor: col-resize; z-index: 5; }
  .split-handle.hidden { visibility: hidden; }
  .split-handle::after { content: ""; position: absolute; top: 0; bottom: 0; left: 3px; width: 1px; background: var(--line); transition: background var(--ease); }
  .split-handle:hover::after { left: 2px; width: 3px; background: var(--accent); }
</style>
