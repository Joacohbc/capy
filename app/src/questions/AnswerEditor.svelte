<script>
  // The note editor without what an answer does not need: no title, history or file buttons.
  import { untrack } from "svelte";
  import { NoteEditor } from "carpinote-editor";
  import { createAnswerHost } from "@/questions/answerHost.js";

  let { draft, onDraft, onNotice, zoom = 1 } = $props();
  let editor;
  // When it closes it gives its last text to whoever opened it, not to the one that takes its place.
  const host = untrack(() => createAnswerHost({ draft, onDraft, onNotice: (text) => onNotice(text) }));

  /** Gives the last edits to `onDraft`. */
  export const flush = () => host.flush(() => editor.saveNow());
</script>

<div class="capy-note answer" style="--capy-note-zoom:{zoom}">
  <NoteEditor bind:this={editor} {host} />
</div>

<style>
  .answer { display: flex; flex: 1; min-height: 0; min-width: 0; }
  .answer :global(.note-editor) { flex: 1; min-height: 0; min-width: 0; --cn-note-zoom: var(--capy-note-zoom, 1) !important; }
  .answer :global(.actions-bar), .answer :global(.toolbar input), .answer :global(.toolbar button[title^="Insert"][title*="imag"]) { display: none; }
</style>
