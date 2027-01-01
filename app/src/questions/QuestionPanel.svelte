<script module>
  /** Question → a text over the limit, which the layout does not keep. It lasts as long as the window. */
  const longTexts = new Map();
</script>

<script>
  // What an agent asks with `ask`: its context, the options and an editor for the answer, which
  // goes to the terminal of that agent and nowhere else.
  import { onDestroy, onMount, tick, untrack } from "svelte";
  import MarkdownViewer from "@/viewers/MarkdownViewer.svelte";
  import { invoke } from "@/lib/ipc.js";
  import { hasFeature } from "@/lib/platform.js";
  import { t } from "@/lib/i18n.js";
  import { answerText, bytesOf, draftPatch, MAX_ANSWER_BYTES, whyNotSend } from "@/questions/questions.js";

  let {
    state: asked,
    /** What the daemon sees in the terminal that asked: `{ agent, state }` or null. */
    agent = null,
    /** This window has seen that agent since it asked, so Enter is safe. */
    isKnown = false,
    /** The agent asked nothing after this. */
    isLast = true,
    /** The panel is in a Space of this machine; the layout of another may say anything. */
    isLocal = true,
    focused = false,
    themeTick = 0,
    tokenColors = null,
    zoom = 1,
    onState = () => {},
    onNotice = () => {},
    onFocusRequest = () => {},
    onOpenPath = () => {},
  } = $props();

  const AGAIN_AFTER_MS = 1000;
  /** Longer than the editor takes to give its text. */
  const NO_TEXT_AFTER_MS = 3000;

  const isHere = $derived(isLocal && hasFeature("agentPanels"));
  // The editor gives its last text when it closes, and by then the panel may show another question.
  const id = untrack(() => asked.id);
  const change = (patch) => onState(patch, id);
  let root = $state(null);
  let editor = $state.raw(null);
  let isContextGone = $state(false);
  let isSending = $state(false);
  let error = $state("");
  /** Escape was the last key in the editor, so Tab leaves it. */
  let isLeaving = false;
  const wasTaken = $derived(asked.answered === "taken");
  const whyNot = (question) => whyNotSend(question, agent, isLast);
  const refusal = $derived(whyNot(asked));

  onMount(() => {
    if (!isHere) return;
    // The editor starts again from the last text that was kept.
    const isTooLong = longTexts.has(id);
    if (asked.isWriting || Boolean(asked.isTooLong) !== isTooLong) change({ isWriting: false, isTooLong });
    if (!asked.context) return;
    invoke("file_read", { path: asked.context, host: null }).catch(() => (isContextGone = true));
  });

  // The editor gives its text a while after the last key, and handles these events itself. What it
  // refuses, like an image, gives no text: then nobody is writing.
  let refused = null;
  const report = untrack(() => onState);
  onDestroy(() => {
    if (refused === null) return;
    clearTimeout(refused);
    // The editor may still give its text, and a later question must not wait for a panel that left.
    setTimeout(() => report({ isWriting: false }, id), NO_TEXT_AFTER_MS);
  });
  function write() {
    if (!asked.isWriting) change({ isWriting: true });
    clearTimeout(refused);
    refused = setTimeout(() => {
      refused = null;
      if (asked.isWriting) change({ isWriting: false });
    }, NO_TEXT_AFTER_MS);
  }

  /** The text the editor was opened with or gave. Another one comes from another window. */
  let known = untrack(() => longTexts.get(id) ?? asked.draft ?? "");
  let opened = $state.raw({ draft: known });
  $effect(() => {
    const { draft = "", isWriting } = asked;
    if (draft === known || isWriting || longTexts.has(id)) return;
    known = draft;
    opened = { draft };
  });

  function keep(draft) {
    clearTimeout(refused);
    refused = null;
    known = draft;
    if (bytesOf(draft) > MAX_ANSWER_BYTES) longTexts.set(id, draft);
    else longTexts.delete(id);
    change(draftPatch(draft));
  }

  // The editor only takes the keyboard on its own lines, not on the empty room below them.
  function onWriteClick(e) {
    if (!e.target.closest("[contenteditable], button, input, a")) e.currentTarget.querySelector("[contenteditable='true']")?.focus();
  }

  // A click on the chosen option takes it back.
  const choose = (index) => change({ option: asked.option === index ? null : index });

  // Only the options scroll: the browser would also move the panels. With the arrow keys it only
  // brings the round button into view, not the whole option.
  const reveal = (input) => input.closest("label").scrollIntoView({ block: "nearest" });

  async function send({ again = false } = {}) {
    if (isSending || (asked.answered && !again) || whyNot(asked)) return;
    isSending = true;
    error = "";
    try {
      await editor?.flush();
      // The editor may just have given its last edits.
      const reason = whyNot({ ...asked, isWriting: false });
      if (reason) throw reason;
      const { terminal, started, agent: name, process } = asked;
      const { option = null, draft = "" } = asked;
      const asker = { id, terminal, started, agent: name, ...(process ? { process } : {}) };
      const answered = await invoke("question_answer", { asker, text: answerText(asked), enter: isKnown || Boolean(process), again });
      // What changed while it was being sent did not reach the agent.
      change(answered === "taken" ? { answered } : { answered, option, draft });
      // The control that had the keyboard is gone.
      await tick();
      if (focused && root && !root.contains(document.activeElement)) root.focus({ preventScroll: true });
      // The button now sends it again: the second click of a double one must not.
      if (answered === "taken") await new Promise((resolve) => setTimeout(resolve, AGAIN_AFTER_MS));
    } catch (e) {
      error = String(e?.message ?? e);
    }
    isSending = false;
  }

  // Going to the panel with a shortcut takes the keyboard to the answer, as a click would.
  // The editor arrives later, so it is tried again then. A question that arrives in the panel that
  // already had the focus leaves the keyboard where the user is typing.
  let wasFocused = untrack(() => focused);
  const isBusy = (element) => element && element !== document.body && !element.closest("button, [role='tab']") && !root.contains(element);
  $effect(() => {
    void editor;
    if (!focused) wasFocused = false;
    if (!focused || !root || (wasFocused && isBusy(document.activeElement)) || (root.contains(document.activeElement) && document.activeElement !== root)) return;
    const find = (selector) => root.querySelector(selector);
    const control = find(".options input:checked") ?? find(".options input") ?? find(".write [contenteditable='true']") ?? root;
    control.focus({ preventScroll: true });
    if (control.matches("input")) reveal(control);
  });

  function onKeyDown(e) {
    // Tab writes in the editor; after Escape it goes to the next control.
    if (e.target.closest?.(".write")) {
      if (e.key === "Tab" && isLeaving) e.stopPropagation();
      if (e.key !== "Shift") isLeaving = e.key === "Escape";
    }
    if (e.key !== "Enter" || !e.ctrlKey || e.shiftKey || e.altKey || e.metaKey) return;
    e.preventDefault();
    e.stopPropagation();
    if (!e.repeat) send();
  }
  // Space only chooses in a radio button; here it also takes the option back, like a click.
  function onOptionKey(e, index) {
    if (e.key !== " " || asked.option !== index) return;
    e.preventDefault();
    choose(index);
  }
</script>

{#if !isHere}
  <p class="elsewhere">{t("Ábrelo en capy de escritorio")}</p>
{:else}
  <!-- svelte-ignore a11y_no_static_element_interactions -->
  <div class="question" bind:this={root} tabindex="-1" onmousedown={onFocusRequest} onkeydowncapture={onKeyDown}>
    {#if asked.context && !isContextGone}
      <div class="context">
        <MarkdownViewer isBare path={asked.context} relativePath="" {focused} {themeTick} {tokenColors} {zoom} {onOpenPath} {onNotice} />
      </div>
    {/if}
    <div class="ask" style="font-size:{13 * zoom}px">
      <div class="scroll">
        {#if isContextGone}<p class="note">{t("El contexto de esta pregunta ya no está")}</p>{/if}
        <h2>{asked.question}</h2>
        {#if asked.answered && !wasTaken}
          <div class="form">
            {#if asked.answered === "sent"}<p class="note" role="status">{t("Respuesta enviada a {agent}", { agent: asked.agent })}</p>
            {:else}<p class="pending" role="status">{t("La respuesta quedó escrita en la terminal de {agent}: pulsa Enter allí para enviarla", { agent: asked.agent })}</p>{/if}
            <pre>{answerText(asked)}</pre>
          </div>
        {:else}
          <div class="form">
            {#if asked.options?.length}
              <div class="options" role="radiogroup" aria-label={asked.question}>
                {#each asked.options as option, index (index)}
                  <label class:on={asked.option === index}>
                    <input type="radio" name="option-{id}" checked={asked.option === index} onclick={(e) => { choose(index); reveal(e.currentTarget); }} onkeydown={(e) => onOptionKey(e, index)} />
                    <span>{option}</span>
                  </label>
                {/each}
              </div>
            {/if}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div class="write" role="group" aria-label={t("Tu respuesta")} onclick={onWriteClick} onbeforeinputcapture={write} onpastecapture={write} ondropcapture={write}>
              {#await import("@/questions/AnswerEditor.svelte") then { default: AnswerEditor }}
                {#key opened}
                  <div class="sheet"><AnswerEditor bind:this={editor} draft={opened.draft} onDraft={(draft) => keep(draft)} {onNotice} {zoom} /></div>
                {/key}
              {/await}
            </div>
          </div>
        {/if}
      </div>
      {#if !asked.answered || wasTaken}
        <footer>
          <span class="status" class:failed={Boolean(error) && !refusal} role="status">
            {#if refusal}{wasTaken ? `${t("Ya se respondió")} · ` : ""}{refusal}{:else if error}{error}{:else if wasTaken}{t("Ya se respondió")}{:else if !isKnown && !asked.process}{t("Se escribirá en su terminal sin pulsar Enter")}{/if}
          </span>
          <button class:primary={!wasTaken} aria-keyshortcuts={wasTaken ? undefined : "Control+Enter"} onclick={() => send({ again: wasTaken })} disabled={isSending || Boolean(refusal)}>{wasTaken ? t("Volver a enviar") : t("Enviar respuesta")}{#if !wasTaken}<kbd>Ctrl+Enter</kbd>{/if}</button>
        </footer>
      {/if}
    </div>
  </div>
{/if}

<style>
  .sheet { display: contents; }
  .elsewhere { display: grid; place-items: center; height: 100%; margin: 0; padding: 16px; text-align: center; font-size: 12px; color: var(--fg-muted); }
  .question { position: absolute; inset: 0; outline: none; display: flex; flex-direction: column; background: var(--bg-card); }
  .context { display: flex; flex-direction: column; flex: 0 1 auto; max-height: 50%; min-height: 0; border-bottom: 1px solid var(--line); }
  .ask { container-type: inline-size; flex: 1 1 0; min-height: 0; display: flex; flex-direction: column; color: var(--fg); }
  .scroll { flex: 1 1 0; min-height: 0; display: flex; flex-direction: column; gap: 10px; padding: 12px; overflow: auto; }
  h2 { margin: 0; font-size: 1.1em; font-weight: 600; overflow-wrap: anywhere; }
  .pending { margin: 0; padding: 8px 10px; border: 1px solid var(--warning); border-radius: var(--radius-ctl); }
  .note { margin: 0; font-size: 0.92em; color: var(--fg-muted); }
  pre { margin: 0; padding: 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-app); font: inherit; white-space: pre-wrap; overflow-wrap: anywhere; }
  .form { flex: 1 0 auto; display: flex; flex-direction: column; gap: 10px; }
  .options { display: flex; flex-direction: column; gap: 4px; }
  .options label { display: flex; align-items: baseline; gap: 8px; padding: 6px 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); cursor: pointer; transition: background var(--ease), border-color var(--ease); }
  .options label:hover { background: var(--bg-hover); }
  .options label.on { background: var(--bg-selected); border-color: var(--accent); }
  .options input { appearance: none; font: inherit; align-self: center; flex-shrink: 0; width: 1.1em; height: 1.1em; margin: 0; border: 1px solid var(--fg-muted); border-radius: 50%; }
  .options input:checked { border: 0.3em solid var(--accent); }
  /* Not `:focus-visible`: WebKitGTK forgets it after an arrow key. */
  .options input:focus { outline: 1px solid var(--accent); outline-offset: 2px; }
  .options span { min-width: 0; overflow-wrap: anywhere; }
  .write { flex: 1 0 150px; height: 150px; display: flex; border: 1px solid var(--line); border-radius: var(--radius-ctl); overflow: hidden; }
  .write:focus-within { border-color: var(--accent); }
  footer { flex-shrink: 0; padding: 10px 12px; border-top: 1px solid var(--line); display: flex; flex-wrap: wrap; align-items: center; justify-content: flex-end; gap: 8px; }
  .status { flex: 1 1 140px; min-width: 0; font-size: 0.92em; color: var(--fg-muted); overflow-wrap: anywhere; }
  .status.failed { color: var(--danger); }
  footer button { min-height: 2.35em; padding: 0 12px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-selected); color: var(--fg); font: inherit; font-size: 0.92em; cursor: pointer; }
  footer button:focus-visible { outline: 1px solid var(--accent); outline-offset: 2px; }
  kbd { margin-left: 10px; font-family: var(--font-mono); font-size: 0.85em; }
  @container (max-width: 280px) { kbd { display: none; } }
  footer button:hover:not(:disabled) { background: var(--bg-hover); }
  footer button:disabled { opacity: 0.4; cursor: default; }
  footer .primary { background: var(--accent); border-color: transparent; color: var(--accent-fg); font-weight: 600; }
  footer .primary:hover:not(:disabled) { background: var(--accent); filter: brightness(1.1); }
</style>
