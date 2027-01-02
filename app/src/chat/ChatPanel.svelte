<script module>
  /** What the user is writing in each conversation, while the window lasts. */
  const drafts = new Map();
</script>

<script>
  // The chat of the agents (D71): the conversations on the left, one of them on the right.
  import { onDestroy, tick, untrack } from "svelte";
  import { dateTimeAgo, relativeTime } from "@/git/model.js";
  import { invoke } from "@/lib/ipc.js";
  import Icon from "@/lib/Icon.svelte";
  import { t } from "@/lib/i18n.js";
  import { answersElsewhere, canClear, candidates, deliveryOf, endOf, isFollowUp, isInSpace, listing, nameOf, orchestratorRoom, unreadForUser } from "@/chat/chat.js";
  import { stateLabel } from "@/agents/states.js";
  import { plainText } from "@/control/spaceEvents.js";
  import ChatFile from "@/chat/ChatFile.svelte";
  import ChatText from "@/chat/ChatText.svelte";

  let {
    rooms,
    agents = [],
    selected = null,
    currentSpace = null,
    spaces = [],
    /** `{ number }` of a message to show, or null for only the conversation; a new object each time. */
    target = null,
    onTarget = () => {},
    focused = false,
    focusTick = 0,
    zoom = 1,
    themeTick = 0,
    tokenColors = null,
    agentIcon = () => null,
    onSelect = () => {},
    /** Goes to a message, by its number, also of another conversation. */
    onMessage = () => {},
    onChanged = () => {},
    onNotice = () => {},
    /** "all" for the conversations of every Space; else only those of the current one. */
    view = null,
    /** `(view, isKept)`: whether the conversation that is open is in that view too. */
    onView = () => {},
    onLead = () => {},
    /** Asks the user which of these agents leads the current Space. */
    onPickLead = () => {},
    /** Asks the user before it clears these conversations. */
    onClear = () => {},
    onTerminal = () => {},
    onFocusRequest = () => {},
    onOpenPath = () => {},
  } = $props();

  // Derived: `focused` is read again with every change of the tab, and would take the focus each time.
  const isFocused = $derived(focused);

  const TICK_MS = 30_000;
  const NEAR_END_PX = 40;
  const TARGET_MARK_MS = 2000;
  const EMPTY = { text: "", files: [] };
  const leadKey = $derived(currentSpace ? orchestratorRoom(rooms, currentSpace) : null);
  /** The conversation that it opened by itself: it stays if the user changes the orchestrator from there. */
  let opened = $state(null);
  const room = $derived(rooms.find((one) => one.key === selected) ?? rooms.find((one) => one.key === opened) ?? rooms.find((one) => one.key === leadKey) ?? rooms[0] ?? null);
  // What the user was taken to is always in the list.
  const isAll = $derived(!currentSpace || view === "all" || Boolean(room && !isInSpace(room, currentSpace)));
  const groups = $derived(listing(rooms, { spaceId: isAll ? null : currentSpace, currentSpace, spaces }));
  const choices = $derived(!isAll && !leadKey ? candidates(rooms, currentSpace) : []);
  const unreadOutside = $derived(currentSpace ? unreadForUser(rooms.filter((one) => !isInSpace(one, currentSpace))).count : 0);
  /** Null: open only if it has the conversation that is shown. */
  let isPastShown = $state(null);
  const isOpenGroup = (group) => group.key !== "past" || (isPastShown ?? group.rooms.some((one) => one.key === key));
  const byNumber = $derived(new Map(rooms.flatMap((one) => one.messages).map((message) => [message.number, message])));
  const elsewhere = $derived(answersElsewhere(rooms, room));
  const agentRoom = $derived(room?.kind === "direct" && room.members.length === 1 && room.members[0].isOpen ? room.members[0] : null);
  const agentSpaceName = $derived(agentRoom ? (spaces.find((one) => one.id === agentRoom.spaceId)?.name ?? agentRoom.space ?? "") : "");
  const leadsHere = $derived(Boolean(agentRoom?.spaceId && room?.leads === agentRoom.spaceId));
  const canLead = $derived(Boolean(agentRoom?.spaceId && !agentRoom.guest && agentSpaceName));
  const leadLabel = $derived(leadsHere ? t("Quitar como orquestador") : t("Elegir como orquestador de {space}", { space: agentSpaceName }));
  let now = $state(Date.now() / 1000);
  let isWindowActive = $state(document.hasFocus());
  /** In a narrow panel there is only room for the list or for the conversation. */
  let isListing = $state(untrack(() => !selected && !leadKey));
  let scroller = $state(null);
  let content = $state(null);
  let input = $state(null);
  let pathInput = $state(null);
  let isAtEnd = true;
  let draft = $state(EMPTY);
  let path = $state("");
  let isAdding = $state(false);
  let isSending = $state(false);
  let error = $state("");
  let marked = $state(null);
  let markTimer = null;
  /** The end does not take the place of the message it was taken to. */
  let isHeld = false;
  let aim = 0;
  const letGo = () => {
    clearTimeout(markTimer);
    marked = null;
    isHeld = false;
    aim++;
  };
  onDestroy(letGo);

  $effect(() => {
    const timer = setInterval(() => (now = Date.now() / 1000), TICK_MS);
    return () => clearInterval(timer);
  });

  $effect(() => {
    if (selected != null || !leadKey || untrack(() => opened)) return;
    opened = leadKey;
    isListing = false;
  });

  const key = $derived(room?.key ?? null);
  $effect(() => {
    draft = drafts.get(key) ?? EMPTY;
    untrack(() => {
      isAdding = false;
      // Folded, it would hide the one that is shown.
      if (isPastShown === false) isPastShown = null;
      path = error = "";
      isAtEnd = true;
      letGo();
    });
    tick().then(goToEnd);
  });

  // Once: the panel is made again each time its tab is shown.
  $effect(() => {
    if (!target) return;
    const { number } = target;
    untrack(() => {
      letGo();
      isListing = false;
      isHeld = number != null;
      onTarget();
    });
    if (number == null) return;
    const own = aim;
    tick().then(async () => {
      if (own !== aim) return;
      if (!untrack(() => room?.messages.some((message) => message.number === number))) {
        isHeld = false;
        return onNotice(t("Ese mensaje ya no está"));
      }
      marked = number;
      markTimer = setTimeout(letGo, TARGET_MARK_MS);
      await tick();
      if (own !== aim) return;
      content?.querySelector(`[data-number="${number}"]`)?.scrollIntoView({ block: "center" });
      // The first messages need no scroll, which would tell that it is not at the end.
      if (scroller) onScroll();
    });
  });

  const goToEnd = () => !isHeld && scroller && isAtEnd && (scroller.scrollTop = scroller.scrollHeight);
  // Diagrams and previews make it taller after the message is there.
  $effect(() => {
    if (!content) return;
    const observer = new ResizeObserver(goToEnd);
    observer.observe(content);
    return () => observer.disconnect();
  });
  const onScroll = () => (isAtEnd = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < NEAR_END_PX);

  // Only what is in front of the user counts as seen.
  let asked = "";
  $effect(() => {
    if (!focused || !isWindowActive || !room?.unread) return;
    const mark = `${room.key} ${room.last}`;
    if (mark === asked) return;
    asked = mark;
    invoke("chat_see", { conversation: room.key, number: room.last }).then(onChanged, (e) => console.error("chat_see", e));
  });

  $effect(() => {
    void [key, focusTick];
    const field = isFocused && !isListing ? input : null;
    untrack(() => field?.focus({ preventScroll: true }));
  });

  function choose(next) {
    isListing = false;
    // It was shown for a conversation of another Space: the list does not change under the pointer.
    if (currentSpace && isAll && view !== "all") onView("all", true);
    onSelect(next);
  }

  function edit(change) {
    draft = { ...draft, ...change };
    drafts.set(key, draft);
  }

  function addPath() {
    const file = path.trim();
    if (file && !file.startsWith("/")) return (error = t("Escribe la ruta completa del archivo"));
    if (file && !draft.files.includes(file)) edit({ files: [...draft.files, file] });
    path = error = "";
    isAdding = false;
    input?.focus();
  }

  async function send() {
    if (isSending || !room?.room || (!draft.text.trim() && !draft.files.length)) return;
    isSending = true;
    error = "";
    const [target, sent, own] = [key, draft, aim];
    try {
      const names = agents.map(({ agent, sessionId }) => ({ agent, terminal: sessionId }));
      await invoke("chat_say", { room: room.room, text: sent.text, files: sent.files, names });
      if (drafts.get(target) === sent) drafts.delete(target);
      if (key === target && draft === sent) draft = EMPTY;
      // Unless meanwhile the user went to another conversation or message.
      if (own === aim) {
        letGo();
        isAtEnd = true;
      }
      onChanged();
    } catch (e) {
      error = String(e?.message ?? e);
    }
    isSending = false;
  }

  function onInputKey(e) {
    if (e.key !== "Enter" || e.shiftKey || e.isComposing || e.keyCode === 229) return;
    e.preventDefault();
    send();
  }
  function onPathKey(e) {
    if (e.key !== "Enter" && e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    if (e.key === "Escape") path = "";
    addPath();
  }
  function startPath() {
    isAdding = true;
    tick().then(() => pathInput?.focus());
  }

  const iconOf = (one) => (one.kind === "direct" && one.members.length === 1 && one.members[0].agent ? agentIcon(one.members[0].agent) : null);
  const lineOf = (message) => `${nameOf(message.from)}: ${plainText(message.text.length > 400 ? `${message.text.slice(0, 400)}…` : message.text).slice(0, 120) || message.files[0] || ""}`;
  const previewOf = (one) => (one.messages.length ? lineOf(one.messages.at(-1)) : "");
  const isOneAgent = (one) => one.kind === "direct" && one.members.length === 1;
  const isNameless = (one) => isOneAgent(one) && one.members[0].isNamed === false;
  const labelOf = (one) => (isNameless(one) ? t("Sin nombre") : one.title);
  /** Who it is, or of which Space. */
  const aboutOf = (one) => {
    if (one.kind === "direct") return metaOf(one);
    if (one.kind === "topic") return [one.spaceId ? t("Tema de {space}", { space: one.spaceName }) : t("Tema global"), endOf(one)].filter(Boolean).join(" · ");
    return "";
  };
  function changeView(next) {
    const isKept = next === "all" || !room || isInSpace(room, currentSpace);
    // The list stays: nothing else opens by itself.
    if (!isKept) opened = leadKey;
    onView(next, isKept);
  }
  const spaceNameOf = (one) => spaces.find((space) => space.id === one.leads)?.name ?? one.members.find((member) => member.spaceId === one.leads && member.space)?.space ?? one.leads;
  const metaOf = (one) => one.members.map((member) => [member.agent, member.state && stateLabel(member.state), member.guest ? t("invitado") : null, member.space, member.tab].filter(Boolean).join(", ")).filter(Boolean).join(" · ");
</script>

<svelte:window onfocus={() => (isWindowActive = true)} onblur={() => (isWindowActive = false)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="chat" class:is-listing={isListing} style="font-size:{13 * zoom}px" onmousedown={onFocusRequest}>
  <nav aria-label={t("Conversaciones")}>
    {#if currentSpace}
      <div class="views" role="group" aria-label={t("Qué conversaciones se ven")}>
        <button aria-pressed={!isAll} onclick={() => changeView(null)}>{t("Este espacio")}</button>
        <button aria-pressed={isAll} onclick={() => changeView("all")}>{t("Todos los espacios")}{#if !isAll && unreadOutside}<span class="unread" aria-label={t("Sin leer: {n}", { n: unreadOutside })}>{unreadOutside}</span>{/if}</button>
      </div>
    {/if}
    {#if choices.length}
      <button class="pick-lead" onclick={() => onPickLead(choices)}><Icon name="crown" size={14} />{t("Elegir orquestador")}</button>
    {/if}
    {#each groups as group (group.key)}
      {#if group.key === "past"}
        <div class="past">
          <button class="fold" aria-expanded={isOpenGroup(group)} onclick={() => (isPastShown = !isOpenGroup(group))}><Icon name={isOpenGroup(group) ? "chevronDown" : "chevronRight"} size={14} />{group.title} ({group.rooms.length})</button>
          {#if isOpenGroup(group)}<button class="clear-all" onclick={() => onClear(group.rooms)}>{t("Limpiar todos")}</button>{/if}
        </div>
      {:else}
        <h3>{#if group.icon}<Icon name={group.icon} size={14} />{/if}{group.title}</h3>
      {/if}
      {#each isOpenGroup(group) ? group.rooms : [] as one (one.key)}
        <div class="row">
        <button class="room" class:selected={one.key === key} aria-current={one.key === key} onclick={() => choose(one.key)}>
          {#if iconOf(one)}<img src={iconOf(one)} alt="" width="16" height="16" />{:else}<Icon name={{ global: "globe", space: "panel", topic: "chat", direct: "agents" }[one.kind]} size={16} />{/if}
          <span class="about">
            <span class="title-row">
              <span class="title" class:is-nameless={isNameless(one)}>{labelOf(one)}</span>
              {#if one.leads}<span class="crown"><Icon name="crown" size={12} title={t("Orquestador de {space}", { space: spaceNameOf(one) })} /></span>{/if}
              {#if isOneAgent(one) && one.room}<span class="ear" class:listens={one.listens} role="img" aria-label={one.listens ? t("Escucha ahora") : t("No está escuchando")} title={one.listens ? t("Escucha ahora") : t("No está escuchando")}></span>{/if}
            </span>
            {#if aboutOf(one)}<span class="last">{aboutOf(one)}</span>{/if}
            {#if previewOf(one)}<span class="last">{previewOf(one)}</span>{/if}
          </span>
          {#if one.unread}<span class="unread" aria-label={t("Sin leer: {n}", { n: one.unread })}>{one.unread}</span>{/if}
        </button>
        {#if canClear(one)}
          {@const label = one.kind === "topic" ? t("Eliminar el tema {name}", { name: one.title }) : t("Vaciar la conversación con {name}", { name: one.title })}
          <button class="clear" aria-label={label} title={label} onclick={() => onClear([one])}><Icon name="trash" size={14} /></button>
        {/if}
        </div>
      {/each}
    {/each}
  </nav>
  {#if room}
    <section>
      <header>
        <button class="back" aria-label={t("Conversaciones")} onclick={() => (isListing = true)}><Icon name="chevronLeft" size={14} /></button>
        <div class="heading">
          <b>{labelOf(room)}</b>
          <span class="status">
            {#if agentRoom}
              {room.listens ? t("Escucha ahora") : t("No está escuchando: lo recibirá cuando revise sus mensajes")}{metaOf(room) ? ` · ${metaOf(room)}` : ""}
            {:else if room.kind === "direct"}{metaOf(room)}
            {:else if room.kind === "global"}{t("Los agentes conectados de todos los espacios")}
            {:else if room.kind === "topic"}{aboutOf(room)}{#if room.followers?.length}{` · ${t("Lo siguen {names}", { names: room.followers.join(", ") })}`}{:else if !room.isOver}{` · ${t("Nadie lo sigue todavía")}`}{/if}{#if room.isOver}{` · ${t("Si escribes, se abre de nuevo")}`}{/if}
            {:else}{t("Los agentes de este espacio")}{/if}
          </span>
        </div>
        <div class="actions">
          {#if canLead}
            <button class="action" aria-label={leadLabel} aria-pressed={leadsHere ? "true" : "false"} title={leadLabel} onclick={() => onLead(agentRoom.spaceId, leadsHere ? null : [agentRoom.terminal, agentRoom.started])}>
              <Icon name="crown" size={14} />
              <span class="action-text">{leadLabel}</span>
            </button>
          {/if}
          {#if agentRoom && !agentRoom.guest && !room.listens}
            <button class="action" aria-label={t("Ir a su terminal")} title={t("Ir a su terminal")} onclick={() => onTerminal(agentRoom.terminal)}>
              <Icon name="terminal" size={14} />
              <span class="action-text">{t("Ir a su terminal")}</span>
            </button>
          {/if}
        </div>
      </header>
      <div class="messages" bind:this={scroller} onscroll={onScroll}>
        <div bind:this={content} role="log">
          {#each room.messages as message, i (message.number)}
            {@const delivery = deliveryOf(message, room)}
            {@const original = byNumber.get(message.replyTo)}
            <article class:mine={message.isUser} class:follows={isFollowUp(message, room.messages[i - 1])} class:is-target={marked === message.number} data-number={message.number}>
              {#if !isFollowUp(message, room.messages[i - 1])}
                <div class="head">
                  {#if message.agent}<img src={agentIcon(message.agent)} alt="" width="14" height="14" />{/if}
                  <b>{nameOf(message.from)}</b>
                  {#if message.agent && message.agent !== message.from}<span>{message.agent}</span>{/if}
                  {#if message.space && room.kind !== "space"}<span>{message.space.name}</span>{/if}
                  <time title={dateTimeAgo(message.at, now)}>{relativeTime(message.at, now)}</time>
                </div>
              {/if}
              <div class="bubble">
                {#if original}
                  <button class="quote" title={t("Ir al mensaje que responde")} aria-label={`${t("Ir al mensaje que responde")}: ${lineOf(original)}`} onclick={() => onMessage(original.number)}>{lineOf(original)}</button>
                {:else if message.replyTo != null}
                  <p class="quote">{t("Responde a un mensaje que ya no está")}</p>
                {/if}
                {#if message.text}<ChatText text={message.text} {themeTick} {onOpenPath} {onNotice} />{/if}
                {#each message.files as file (file)}<ChatFile path={file} {themeTick} {tokenColors} {zoom} {onOpenPath} {onNotice} />{/each}
              </div>
              {#if delivery}<p class="heard">{delivery}</p>{/if}
            </article>
          {:else}
            <p class="empty">{t("Aún no hay mensajes. Lo que escribas aquí le llega a cada agente cuando lee sus mensajes o usa listen: no lo interrumpe.")}</p>
          {/each}
        </div>
      </div>
      <footer>
        <div class="elsewheres" role="status" aria-atomic="false">
          {#each elsewhere as one (one.key)}
            <button class="elsewhere" onclick={() => choose(one.key)}><Icon name="chat" size={14} /><span>{t("{name} te escribió en su conversación directa", { name: one.title })}</span> <b>{t("Ver")}</b></button>
          {/each}
        </div>
        {#if error}<p class="error" role="alert">{error}</p>{/if}
        {#if !room.room}
          <p class="empty">{t("Este agente ya no está abierto")}</p>
        {:else}
          <div class="composer">
            {#if draft.files.length || isAdding}
              <div class="files">
                {#each draft.files as file (file)}
                  <span class="file" title={file}>{file.split("/").pop()}<button aria-label={t("Quitar")} onclick={() => edit({ files: draft.files.filter((one) => one !== file) })}><Icon name="close" size={11} /></button></span>
                {/each}
                {#if isAdding}<input bind:this={pathInput} bind:value={path} placeholder={t("Ruta completa del archivo")} onkeydown={onPathKey} onblur={() => path.trim() ? addPath() : (isAdding = false)} />{/if}
              </div>
            {/if}
            <div class="write">
              <button title={t("Adjuntar la ruta de un archivo")} aria-label={t("Adjuntar la ruta de un archivo")} onclick={startPath}><Icon name="paperclip" size={15} /></button>
              <textarea bind:this={input} rows={Math.min(8, draft.text.split("\n").length)} value={draft.text} oninput={(e) => edit({ text: e.currentTarget.value })} onkeydown={onInputKey} placeholder={t("Escribe a {name}", { name: room.title })} aria-label={t("Mensaje")}></textarea>
              <button class="send" title={t("Enviar (Enter); otra línea: Mayús+Enter")} aria-label={t("Enviar mensaje")} disabled={isSending || (!draft.text.trim() && !draft.files.length)} onclick={send}><Icon name="send" size={15} /></button>
            </div>
          </div>
        {/if}
      </footer>
    </section>
  {/if}
</div>

<style>
  .chat { position: absolute; inset: 0; display: flex; container: chat / inline-size; color: var(--fg); }
  nav { width: 250px; flex-shrink: 0; padding: 6px; border-right: 1px solid var(--line); overflow-y: auto; }
  h3 { display: flex; align-items: center; gap: 5px; margin: 8px 8px 4px; font-size: 0.85em; font-weight: 600; color: var(--fg-muted); }
  button { border: 0; background: none; color: inherit; font: inherit; cursor: pointer; }
  .views { display: flex; gap: 2px; margin: 2px 2px 8px; padding: 2px; border: 1px solid var(--line); border-radius: var(--radius-ctl); }
  .views button { display: inline-flex; flex: 1; align-items: center; justify-content: center; gap: 5px; padding: 4px 6px; border-radius: 5px; color: var(--fg-muted); font-size: 0.9em; }
  .views button:hover { color: var(--fg); }
  .views button[aria-pressed="true"] { background: var(--bg-raised); color: var(--fg); }
  .pick-lead { display: flex; align-items: center; gap: 6px; box-sizing: border-box; width: 100%; padding: 6px 8px; border-radius: 6px; color: var(--fg-muted); text-align: left; }
  .pick-lead:hover { background: var(--bg-hover); color: var(--fg); }
  .past { display: flex; align-items: center; margin-top: 8px; }
  .fold { display: inline-flex; flex: 1; align-items: center; gap: 4px; padding: 4px 6px; border-radius: 6px; color: var(--fg-muted); font-size: 0.85em; font-weight: 600; }
  .fold:hover, .clear-all:hover { background: var(--bg-hover); color: var(--fg); }
  .clear-all { padding: 4px 8px; border-radius: 6px; color: var(--fg-muted); font-size: 0.85em; }
  .row { position: relative; }
  .clear { position: absolute; top: calc(50% - 11px); right: 6px; display: flex; padding: 4px; border-radius: 5px; background: var(--bg-raised); color: var(--fg-muted); opacity: 0; }
  .row:hover .clear, .clear:focus-visible { opacity: 1; }
  @media (pointer: fine) {
    .row:has(.clear):is(:hover, :has(.clear:focus-visible)) .unread { visibility: hidden; }
  }
  .clear:hover { color: var(--danger); }
  .views button:focus-visible, .pick-lead:focus-visible, .fold:focus-visible, .clear-all:focus-visible, .clear:focus-visible, .room:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .is-nameless { color: var(--fg-muted); font-style: italic; }
  .ear { flex-shrink: 0; box-sizing: border-box; width: 8px; height: 8px; border: 1.5px solid var(--fg-muted); border-radius: 50%; }
  .ear.listens { border-color: var(--success); background: var(--success); }
  .room { display: flex; align-items: center; gap: 8px; box-sizing: border-box; width: 100%; padding: 6px 8px; border-radius: 6px; text-align: left; }
  .room:hover { background: var(--bg-hover); }
  .room.selected { background: var(--bg-raised); }
  .about { display: flex; flex: 1; flex-direction: column; min-width: 0; }
  .title-row { display: flex; align-items: center; gap: 4px; min-width: 0; }
  .title { overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .crown { display: inline-flex; flex-shrink: 0; color: var(--fg-muted); }
  .last { font-size: 0.85em; color: var(--fg-muted); overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .unread { flex-shrink: 0; min-width: 18px; padding: 1px 5px; border-radius: 9px; background: var(--accent); color: var(--accent-fg); font-size: 0.8em; font-weight: 600; text-align: center; }
  section { display: flex; flex: 1; flex-direction: column; min-width: 0; }
  header { display: flex; align-items: center; gap: 8px; padding: 8px 14px; border-bottom: 1px solid var(--line); white-space: nowrap; }
  .heading { display: flex; flex: 1; flex-direction: column; gap: 1px; min-width: 0; }
  .heading b { overflow: hidden; text-overflow: ellipsis; }
  .status { overflow: hidden; color: var(--fg-muted); font-size: 0.9em; text-overflow: ellipsis; }
  .actions { display: flex; align-items: center; gap: 4px; flex-shrink: 0; }
  .action { display: inline-flex; align-items: center; gap: 5px; padding: 4px 7px; border-radius: 6px; color: var(--fg-muted); }
  .action:hover { background: var(--bg-hover); color: var(--fg); }
  .action[aria-pressed="true"] { color: var(--accent); }
  .back { display: none; padding: 2px; }
  .messages { flex: 1; min-height: 0; overflow-y: auto; }
  .messages > div { display: flex; flex-direction: column; padding: 12px 14px; }
  article { display: flex; flex-direction: column; align-items: flex-start; max-width: min(92%, 760px); margin-top: 12px; }
  article.follows { margin-top: 4px; }
  article.mine { align-items: flex-end; align-self: flex-end; }
  article.is-target .bubble { border-color: var(--accent); box-shadow: 0 0 0 2px color-mix(in srgb, var(--accent) 28%, transparent); }
  .head { display: flex; align-items: center; gap: 6px; margin-bottom: 3px; font-size: 0.9em; }
  .head span, time, .heard { color: var(--fg-muted); font-size: 0.9em; }
  .bubble { display: flex; flex-direction: column; gap: 6px; box-sizing: border-box; max-width: 100%; padding: 7px 11px; border: 1px solid var(--line); border-radius: 10px; background: var(--bg-raised); }
  .bubble:has(:global(.preview)), .bubble:has(:global(.drawing)) { width: min(760px, 88cqw); }
  .mine .bubble { border-color: color-mix(in srgb, var(--accent) 45%, transparent); background: color-mix(in srgb, var(--accent) 14%, var(--bg-raised)); }
  .quote { margin: 0; padding: 3px 8px; border-left: 2px solid var(--accent); border-radius: 3px; background: color-mix(in srgb, var(--fg) 6%, transparent); color: var(--fg-muted); font-size: 0.9em; text-align: left; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  button.quote:hover { color: var(--fg); }
  button.quote:focus-visible { outline: 1px solid var(--accent); outline-offset: 1px; }
  .heard { margin: 2px 4px 0; font-size: 0.82em; }
  .empty { margin: 0; color: var(--fg-muted); }
  footer { padding: 8px 14px 12px; }
  .elsewheres { max-height: 110px; overflow-y: auto; }
  .elsewhere { display: flex; align-items: center; gap: 8px; box-sizing: border-box; width: 100%; margin-bottom: var(--gap); padding: 6px 10px; border: 1px solid var(--line); border-radius: var(--radius-ctl); background: var(--bg-raised); text-align: left; transition: background var(--ease); }
  .elsewhere:focus-visible { outline: 1px solid var(--accent); outline-offset: -1px; }
  .elsewhere:hover { background: var(--bg-hover); }
  .elsewhere span { flex: 1; min-width: 0; overflow-wrap: anywhere; }
  .elsewhere b { flex-shrink: 0; color: var(--accent); font-weight: 600; }
  .error { margin: 0 0 6px; color: var(--danger); }
  .files { display: flex; flex-wrap: wrap; gap: 6px; margin-bottom: 6px; }
  .file { display: inline-flex; align-items: center; gap: 4px; padding: 2px 4px 2px 8px; border: 1px solid var(--line); border-radius: 6px; }
  .files input { flex: 1; min-width: 180px; }
  .write { display: flex; align-items: flex-end; gap: 6px; padding: 5px; border: 1px solid var(--line); border-radius: 10px; background: var(--bg-card); }
  .write:focus-within { border-color: var(--accent); }
  .write button { display: flex; padding: 6px; border-radius: 6px; color: var(--fg-muted); }
  .write button:hover:not(:disabled) { background: var(--bg-hover); color: var(--fg); }
  .write .send:not(:disabled) { background: var(--accent); color: var(--accent-fg); }
  .write .send:disabled { opacity: 0.5; cursor: default; }
  textarea { flex: 1; min-width: 0; padding: 5px 2px; border: 0; outline: 0; background: none; color: inherit; font: inherit; line-height: 1.4; resize: none; }
  .files input { padding: 3px 8px; border: 1px solid var(--line); border-radius: 6px; background: var(--bg-card); color: inherit; font: inherit; }
  @container chat (max-width: 760px) {
    .action-text { position: absolute; width: 1px; height: 1px; margin: -1px; padding: 0; overflow: hidden; clip-path: inset(50%); white-space: nowrap; border: 0; }
  }
  @container chat (max-width: 560px) {
    nav { display: none; }
    .back { display: flex; }
    .is-listing nav { display: block; flex: 1; width: auto; border: 0; }
    .is-listing section { display: none; }
    header { gap: 6px; padding: 8px 10px; }
    .status { white-space: normal; }
    .action { padding: 4px; }
  }
  @media (pointer: coarse) {
    .row { display: flex; align-items: center; }
    .room { flex: 1; min-width: 0; }
    .clear { position: static; align-items: center; justify-content: center; background: none; opacity: 1; }
    .clear, .views button, .pick-lead, .fold, .clear-all { min-width: 40px; min-height: 40px; }
    .action, .back { min-width: 40px; min-height: 40px; justify-content: center; }
    .elsewhere, button.quote { min-height: 40px; }
  }
</style>
