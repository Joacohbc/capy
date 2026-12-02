<script>
  // Draws the pets over the layout (.docs/domain-model.md §6). Mounted only while pets.enabled is
  // on. Runs on requestAnimationFrame while a pet moves or swings; while all rest it only wakes for
  // the next sprite frame or state change, and never with the window hidden.
  import { onDestroy, onMount, untrack } from "svelte";
  import { t } from "@/lib/i18n.js";
  import { dragTo, drawY, drop, enter, floorBelow, floorsFrom, emote, isMoving, moodChange, petted, pick, step, tap } from "@/pets/behavior.js";
  import { addSample, petGesture } from "@/pets/petting.js";
  import { frameOf, liveUrl, nextFrameIn, nextRun } from "@/pets/spec.js";

  /** kinds: Map kind → spec (pluginPets); pets: the user's list (instances.js); tileFloors: world.js platforms. */
  /** food: world.js foodSpots; onEat(cell) removes a food tile a pet finished. rest: world.js restSpots. */
  /** petting: petting mode (rubbing a pet pets it; no dragging); onPettingEnd leaves it (Esc); paused: a dialog owns the keyboard. */
  /** moods: pet id → its linked agent's state (working, waiting, done, idle); agents: pet id → that agent's name. */
  /** onLink(id) picks an agent to follow, onUnlink(id) stops, onOpenAgent(id) focuses the agent's terminal. */
  let { kinds, pets, tileFloors = [], food = [], rest = [], scale = 1, petting = false, paused = false, moods = {}, agents = {}, onLink = () => {}, onUnlink = () => {}, onOpenAgent = () => {}, cue = null, onMove, onRename, onRemove, onEat = () => {}, onPettingEnd = () => {} } = $props();

  const FLOORS_EVERY_MS = 250;
  /** Moving pets redraw at most at 30 fps: smooth for a small sprite at a fraction of 60 fps' cost. */
  const MOVING_FRAME_MS = 1000 / 30;
  const MAX_MOVING_DT = 0.05;
  const MAX_RESTING_DT = 1;
  const MIN_REST_MS = 1000 / 24;
  const MAX_REST_MS = 1000;
  const TAP_MS = 300;
  const TAP_PX = 4;
  const HEART_MS = 900;
  /** While a pet is rubbed, a heart at most this often (ms). */
  const PET_HEART_MS = 350;
  const MENU_W = 180;
  /** Room the menu needs above the pointer to open upward; with less (a pet near the top) it opens downward. */
  const MENU_H = 130;
  const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)");

  let host = $state();
  let view = $state.raw([]);
  let hearts = $state.raw([]);
  /** Natural size of each sprite sheet, so it is drawn at its final size (crisp SVG) instead of scaled. */
  let sheets = $state.raw({});
  let menu = $state(null);
  let renaming = $state(null);
  let live = {};
  let raf = 0;
  let timer = 0;
  let last = 0;
  let floorsCache = null;
  let floorsAt = 0;
  let press = null;
  let heartSeq = 0;
  /** What each pet is saying (`capy pet say`): pet id → text; each new one restarts its pet's timer. */
  let says = $state.raw({});
  const sayTimers = new Map();
  const SAY_MS = 4000;
  onDestroy(() => sayTimers.forEach((timer) => clearTimeout(timer)));

  // A `capy pet` request for a pet ({ id, say } or { id, emote, n }): show it once.
  $effect(() => {
    const c = cue;
    if (!c) return;
    untrack(() => {
      if (!live[c.id]) return;
      if (c.say) {
        says = { ...says, [c.id]: c.say };
        clearTimeout(sayTimers.get(c.id));
        sayTimers.set(c.id, setTimeout(() => {
          sayTimers.delete(c.id);
          says = Object.fromEntries(Object.entries(says).filter(([id]) => id !== c.id));
        }, SAY_MS));
      } else if (c.emote) {
        const before = live[c.id];
        live[c.id] = emote(before, c.emote, Math.random, kinds.get(pets.find((p) => p.id === c.id)?.kind)?.animations);
        if (c.emote === "happy" && live[c.id] !== before && !reducedMotion.matches) addHeart(live[c.id]);
      }
      if (host) {
        render();
        wake();
      }
    });
  });

  /** The last mood each pet saw, to react once when its agent changes state. */
  let seenMoods = {};
  /** Pointer samples over each pet in petting mode, and when each last showed a heart. */
  let rubs = {};
  let heartAt = {};

  const sizeOf = (spec) => ({ w: spec.w * spec.scale, h: spec.h * spec.scale });
  const variantOf = (spec, pet) => (spec.animations[pet.state] ?? spec.animations.idle)[pet.v ?? 0] ?? spec.animations.idle[0];

  function sync() {
    const next = {};
    for (const p of pets) {
      const spec = kinds.get(p.kind);
      if (!spec) continue;
      const box = sizeOf(spec);
      next[p.id] = live[p.id] ? { ...live[p.id], ...box } : enter({ id: p.id, x: p.x, y: p.y, dir: 1, vx: 0, vy: 0, angle: 0, av: 0, ...box }, "fall", Math.random, spec.animations);
    }
    live = next;
    render();
    wake();
  }

  $effect(() => {
    pets;
    kinds;
    sync();
  });

  // Its agent started working or waits: a resting pet gets up. It finished its turn: a happy hop.
  $effect(() => {
    const list = pets;
    const now = moods;
    untrack(() => {
      let changed = false;
      for (const p of list) {
        const mood = now[p.id] ?? null;
        const before = seenMoods[p.id] ?? null;
        if (mood === before || !live[p.id]) continue;
        const reaction = moodChange(live[p.id], before, mood, Math.random, kinds.get(p.kind)?.animations);
        live[p.id] = reaction.pet;
        if (reaction.cheer && !reducedMotion.matches) addHeart(reaction.pet);
        changed = true;
      }
      seenMoods = Object.fromEntries(list.map((p) => [p.id, now[p.id] ?? null]));
      if (changed && host) {
        render();
        wake();
      }
    });
  });

  // New or erased platforms or food: recompute floors now so pets react right away.
  $effect(() => {
    tileFloors;
    food;
    rest;
    floorsCache = null;
    if (host) wake();
  });

  function floors(now) {
    if (floorsCache && now - floorsAt < FLOORS_EVERY_MS) return floorsCache;
    const origin = host.getBoundingClientRect();
    const rects = [...host.parentElement.querySelectorAll(".slot")].map((el) => {
      const r = el.getBoundingClientRect();
      return { x: r.left - origin.left, y: r.top - origin.top, w: r.width, h: r.height };
    });
    // The lowest floor is the top of the status bar (`[data-pet-ground]`), so pets never cover it.
    const groundEl = host.parentElement.querySelector("[data-pet-ground]");
    const ground = groundEl ? groundEl.getBoundingClientRect().top - origin.top : host.clientHeight;
    floorsCache = floorsFrom(rects, { w: host.clientWidth, h: Math.min(host.clientHeight, ground) }, tileFloors);
    floorsAt = now;
    return floorsCache;
  }

  /** Per pet: its state, variant, clock and run when last drawn (see nextRun). Not reactive; rebuilt on each render, so removed pets drop out. */
  let runs = {};

  function render() {
    const seen = {};
    view = pets.flatMap((p) => {
      const pet = live[p.id];
      if (!pet) return [];
      const spec = kinds.get(p.kind);
      const anim = variantOf(spec, pet);
      const floorY = floorsCache ? floorBelow(floorsCache, pet).y : pet.y;
      const near = Math.max(0, 1 - Math.max(0, floorY - pet.y) / 240);
      const run = nextRun(runs[p.id], pet);
      seen[p.id] = { state: pet.state, v: pet.v, t: pet.t, run };
      return [{ id: p.id, name: p.name ?? spec.name, spec, pet, live: anim.svg ? liveUrl(anim.svg, run) : null, frame: frameOf(anim, pet.t), row: anim.row, floorY, near, waiting: moods[p.id] === "waiting" }];
    });
    runs = seen;
  }

  function tick(now) {
    raf = 0;
    timer = 0;
    if (!host || document.hidden) return;
    const elapsed = Math.max(0, (now - last) / 1000);
    last = now;
    const ctx = { floors: floors(now), rng: Math.random, still: reducedMotion.matches, food, rest, scale };
    for (const p of pets) {
      const pet = live[p.id];
      if (!pet) continue;
      const spec = kinds.get(p.kind);
      // A dragged pet moves with the pointer; stepping it only swings it and paddles its legs.
      const dt = Math.min(elapsed, isMoving(pet) ? MAX_MOVING_DT : MAX_RESTING_DT);
      const next = step(pet, dt, { ...ctx, speed: spec.speed, anims: spec.animations, flies: spec.flies, diet: spec.diet, swims: spec.swims, mood: moods[p.id] ?? null });
      live[p.id] = next.ate ? { ...next, ate: null } : next;
      if (next.ate) {
        onEat(next.ate);
        if (!reducedMotion.matches) addHeart(next);
      }
    }
    render();
    schedule();
  }

  function schedule() {
    if (raf || timer || document.hidden || !host) return;
    const list = pets.map((p) => [live[p.id], kinds.get(p.kind)]).filter(([pet, spec]) => pet && spec);
    if (!list.length) return;
    if (press?.picked || list.some(([pet]) => isMoving(pet))) {
      const due = last + MOVING_FRAME_MS - performance.now();
      if (due <= 4) raf = requestAnimationFrame(tick);
      else timer = setTimeout(() => (raf = requestAnimationFrame(tick)), due - 4);
      return;
    }
    let wait = Infinity;
    for (const [pet, spec] of list) wait = Math.min(wait, nextFrameIn(variantOf(spec, pet), pet.t), Math.max(0, pet.left));
    timer = setTimeout(() => tick(performance.now()), Math.min(MAX_REST_MS, Math.max(MIN_REST_MS, wait * 1000)));
  }

  /** Restarts the loop right away (new pets, a drop, the window shown again). */
  function wake() {
    cancelAnimationFrame(raf);
    clearTimeout(timer);
    raf = 0;
    timer = 0;
    last = performance.now();
    schedule();
  }

  function pointIn(e) {
    const origin = host.getBoundingClientRect();
    return { x: e.clientX - origin.left, y: e.clientY - origin.top };
  }

  function onDown(e, id) {
    if (e.button !== 0 || !live[id] || petting) return;
    e.preventDefault();
    menu = null;
    const at = pointIn(e);
    press = { id, at, time: performance.now(), lastMove: performance.now(), dx: at.x - live[id].x, dy: at.y - live[id].y, picked: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  }

  /** Petting mode: a rub (back and forth over the pet) pets it, with a heart now and then. */
  function onRub(e, id) {
    const pet = live[id];
    if (!pet) return;
    const now = performance.now();
    rubs[id] = addSample(rubs[id] ?? [], pointIn(e).x, now);
    if (!petGesture(rubs[id], now)) return;
    rubs[id] = [];
    const kind = kinds.get(pets.find((p) => p.id === id)?.kind);
    live[id] = petted(pet, Math.random, kind?.animations);
    if (live[id] !== pet && !reducedMotion.matches && now - (heartAt[id] ?? 0) > PET_HEART_MS) {
      heartAt[id] = now;
      addHeart(live[id]);
    }
    render();
    wake();
  }

  function onPointerMove(e) {
    if (!press || !live[press.id]) return;
    const at = pointIn(e);
    if (!press.picked) {
      if (Math.hypot(at.x - press.at.x, at.y - press.at.y) < TAP_PX) return;
      press.picked = true;
      live[press.id] = pick(live[press.id]);
      wake();
    }
    const pet = live[press.id];
    const now = performance.now();
    // Keep the whole pet inside the layer so it is never clipped at a panel edge.
    const x = Math.min(Math.max(at.x - press.dx, 0), host.clientWidth - pet.w);
    const y = Math.min(Math.max(at.y - press.dy, pet.h), host.clientHeight);
    live[press.id] = dragTo(pet, x, y, (now - press.lastMove) / 1000);
    press.lastMove = now;
    render();
  }

  function onUp() {
    if (!press) return;
    const { id, picked, time } = press;
    press = null;
    const pet = live[id];
    if (!pet) return;
    if (picked) {
      live[id] = drop(pet, pet.x, pet.y);
      onMove(id, pet.x, pet.y);
      floorsCache = null;
    } else if (performance.now() - time < TAP_MS) {
      // A pet whose agent waits for the user takes them to its terminal.
      if (moods[id] === "waiting") onOpenAgent(id);
      live[id] = tap(pet);
      if (!reducedMotion.matches) addHeart(pet);
    }
    wake();
  }

  function addHeart(pet) {
    const heart = { id: ++heartSeq, x: pet.x + pet.w * 0.7, y: pet.y - pet.h };
    hearts = [...hearts, heart];
    setTimeout(() => (hearts = hearts.filter((h) => h.id !== heart.id)), HEART_MS);
  }

  function openMenu(e, item) {
    e.preventDefault();
    press = null;
    const at = pointIn(e);
    // Pets stand on floors near the bottom, so the menu opens upward (downward when there is less
    // than MENU_H above the pointer) and stays inside the layer.
    menu = { id: item.id, agent: agents[item.id] ?? null, name: item.name, x: Math.max(0, Math.min(at.x, host.clientWidth - MENU_W)), y: at.y, down: at.y < MENU_H };
  }

  function startRename() {
    const item = view.find((v) => v.id === menu.id);
    renaming = { id: menu.id, value: item?.name ?? "" };
    menu = null;
  }

  function finishRename(save) {
    if (save && renaming) onRename(renaming.id, renaming.value);
    renaming = null;
  }

  const focusInput = (el) => { el.focus(); el.select(); };

  let resizeObserver;
  function onKey(e) {
    // A dialog or the palette owns Esc while open.
    if (!petting || paused || e.key !== "Escape") return;
    e.preventDefault();
    e.stopPropagation();
    onPettingEnd();
  }

  function onVisibility() {
    if (!document.hidden) wake();
  }

  onMount(() => {
    document.addEventListener("visibilitychange", onVisibility);
    window.addEventListener("keydown", onKey, true);
    resizeObserver = new ResizeObserver(() => (floorsCache = null));
    resizeObserver.observe(host);
  });

  onDestroy(() => {
    cancelAnimationFrame(raf);
    clearTimeout(timer);
    resizeObserver?.disconnect();
    document.removeEventListener("visibilitychange", onVisibility);
    window.removeEventListener("keydown", onKey, true);
    for (const pet of Object.values(live)) onMove(pet.id, pet.x, pet.y);
  });

  /** The box covers [x, x+w] × [y-h, y]; it swings from its top while held or falling, from its feet otherwise. */
  function boxStyle({ pet }) {
    const origin = pet.state === "drag" || pet.state === "fall" ? "50% 12%" : "50% 100%";
    return `width:${pet.w}px;height:${pet.h}px;transform-origin:${origin};transform:translate(${pet.x}px,${drawY(pet) - pet.h}px) rotate(${pet.angle ?? 0}deg)`;
  }

  /** The frame window, mirrored when facing left; while swimming, cut at the waterline. */
  function spriteStyle({ pet }) {
    const below = pet.state === "swim" ? Math.max(0, drawY(pet) - pet.y) : 0;
    return `width:${pet.w}px;height:${pet.h}px;${pet.dir < 0 ? "transform:scaleX(-1);" : ""}${below ? `clip-path:inset(0 0 ${below}px 0)` : ""}`;
  }

  function sheetStyle({ spec, frame, row }) {
    const sheet = sheets[spec.url];
    if (!sheet) return "visibility:hidden";
    return `width:${sheet.w * spec.scale}px;height:${sheet.h * spec.scale}px;left:${-frame * spec.w * spec.scale}px;top:${-row * spec.h * spec.scale}px`;
  }

  function onSheet(e, url) {
    const { naturalWidth: w, naturalHeight: h } = e.currentTarget;
    if (w && h && !sheets[url]) sheets = { ...sheets, [url]: { w, h } };
  }

  function shadowStyle({ pet, floorY, near }) {
    if (pet.state === "swim") return "display:none";
    const w = pet.w * 0.8;
    return `width:${w}px;transform:translate(${pet.x + (pet.w - w) / 2}px,${floorY - 5}px) scale(${0.4 + 0.6 * near});opacity:${0.3 + 0.7 * near}`;
  }
</script>

<svelte:window onclick={() => (menu = null)} />

<div class="pets" class:petting bind:this={host}>
  {#each view as item (item.id)}
    <div class="shadow" style={shadowStyle(item)}></div>
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div
      class="pet"
      class:held={item.pet.state === "drag"}
      title={petting ? undefined : item.name}
      style={boxStyle(item)}
      onpointerdown={(e) => onDown(e, item.id)}
      onpointermove={(e) => (petting ? onRub(e, item.id) : onPointerMove(e))}
      onpointerup={onUp}
      onpointercancel={onUp}
      oncontextmenu={(e) => openMenu(e, item)}
    >
      <div class="sprite" style={spriteStyle(item)}>
        {#if item.live}
          <!-- A live SVG animates itself (CSS inside it); each entry into a state gets a new URL, which restarts it. -->
          <img class="live" src={item.live} alt="" draggable="false" />
        {:else}
          <img src={item.spec.url} alt="" draggable="false" style={sheetStyle(item)} onload={(e) => onSheet(e, item.spec.url)} />
        {/if}
      </div>
    </div>
  {/each}
  {#each view as item (item.id)}
    {#if item.waiting}
      <span class="alert" style="left:{item.pet.x + item.pet.w / 2}px;top:{drawY(item.pet) - item.pet.h - 6}px">!</span>
    {/if}
  {/each}
  {#each view as item (item.id)}
    {#if says[item.id]}
      <span class="say" style="left:{Math.min(Math.max(item.pet.x + item.pet.w / 2, 90), (host?.clientWidth ?? 0) - 90)}px;top:{drawY(item.pet) - item.pet.h - 8}px">{says[item.id]}</span>
    {/if}
  {/each}
  {#each hearts as heart (heart.id)}
    <span class="heart" style="left:{heart.x}px;top:{heart.y}px">♥</span>
  {/each}
  {#if renaming}
    {@const pet = view.find((v) => v.id === renaming.id)?.pet}
    {#if pet}
      <input
        class="rename"
        style="left:{Math.min(Math.max(pet.x + pet.w / 2, 80), (host?.clientWidth ?? 0) - 80)}px;top:{pet.y - pet.h - 8}px"
        maxlength="40"
        placeholder={t("Nombre de la mascota")}
        bind:value={renaming.value}
        use:focusInput
        onkeydown={(e) => { if (e.key === "Enter") finishRename(true); if (e.key === "Escape") finishRename(false); e.stopPropagation(); }}
        onblur={() => finishRename(true)}
      />
    {/if}
  {/if}
  {#if menu}
    <div class="menu" class:down={menu.down} style="left:{menu.x}px;top:{menu.y}px" role="menu">
      <div class="head">{menu.name}</div>
      <button onclick={startRename}>{t("Renombrar")}</button>
      {#if menu.agent}
        <button onclick={() => { onUnlink(menu.id); menu = null; }}>{t("Dejar de seguir a {agent}", { agent: menu.agent })}</button>
      {:else}
        <button onclick={() => { onLink(menu.id); menu = null; }}>{t("Seguir a un agente…")}</button>
      {/if}
      <button class="danger" onclick={() => { onRemove(menu.id); menu = null; }}>{t("Quitar mascota")}</button>
    </div>
  {/if}
</div>

<style>
  /* Over the whole window: above floating panels (z-index 20–21), below drop zones (30), menus, the palette and dialogs. */
  .pets { position: absolute; inset: 0; pointer-events: none; overflow: hidden; z-index: 25; }
  .pet { position: absolute; left: 0; top: 0; pointer-events: auto; cursor: grab; will-change: transform; touch-action: none; }
  .pet.held { cursor: grabbing; }
  .petting .pet { cursor: pointer; }
  .sprite { position: absolute; left: 0; top: 0; overflow: hidden; }
  .sprite img { position: absolute; max-width: none; image-rendering: pixelated; user-select: none; pointer-events: none; }
  .sprite img.live { inset: 0; width: 100%; height: 100%; image-rendering: auto; }
  .shadow { position: absolute; left: 0; top: 0; height: 6px; border-radius: 50%; pointer-events: none; transform-origin: center; background: radial-gradient(closest-side, color-mix(in srgb, var(--bg-app) 85%, transparent), transparent); }
  /* Its agent waits for the user: a small badge over its head. */
  .alert { position: absolute; transform: translate(-50%, -100%); min-width: 16px; height: 16px; padding: 0 4px; box-sizing: border-box; border-radius: var(--radius-chip); background: var(--bg-raised); border: 1px solid var(--warning); color: var(--fg); box-shadow: var(--shadow-pop); font-size: 11px; font-weight: 700; line-height: 16px; text-align: center; pointer-events: none; }
  /* What a pet says (`capy pet say`): plain text, at most 140 characters, wraps at 180 px. */
  .say { position: absolute; transform: translate(-50%, -100%); max-width: 180px; width: max-content; padding: 4px 8px; box-sizing: border-box; border-radius: var(--radius-card); background: var(--bg-raised); border: 1px solid var(--border); color: var(--fg); box-shadow: var(--shadow-pop); font-size: 12px; line-height: 1.35; overflow-wrap: anywhere; pointer-events: none; }
  .heart { position: absolute; transform: translate(-50%, 0); color: var(--danger); font-size: 14px; pointer-events: none; animation: heart 900ms ease-out forwards; }
  @keyframes heart { from { opacity: 1; transform: translate(-50%, 0) scale(0.6); } 30% { transform: translate(-50%, -10px) scale(1.1); } to { opacity: 0; transform: translate(-50%, -34px) scale(1); } }
  .rename { position: absolute; transform: translateX(-50%); width: 160px; height: 24px; padding: 0 8px; pointer-events: auto; background: var(--bg-raised); color: var(--fg); border: 1px solid var(--accent); border-radius: var(--radius-ctl); box-shadow: var(--shadow-pop); font: inherit; outline: none; }
  .menu { position: absolute; transform: translateY(-100%); pointer-events: auto; z-index: 1; width: 180px; box-sizing: border-box; background: var(--bg-raised); border: 1px solid var(--line); border-radius: var(--radius-card); padding: 4px; display: flex; flex-direction: column; box-shadow: var(--shadow-pop); }
  .menu.down { transform: none; }
  .menu .head { font-size: 11px; color: var(--fg-muted); padding: 2px 8px 4px; max-width: 240px; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
  .menu button { background: none; border: 0; cursor: pointer; text-align: left; height: var(--row-h); padding: 0 10px; border-radius: var(--radius-chip); color: var(--fg); }
  .menu button:hover { background: var(--bg-hover); }
  .menu button.danger:hover { color: var(--danger); }
</style>
