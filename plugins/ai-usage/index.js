// Claude Code and Antigravity quota (`claude -p /usage`, `agy -p /usage`, no model turn) plus
// local log totals, collected by collect.mjs in a separate Node process with its own cache.
const INTERVAL_MS = 5 * 60_000;
const WINDOW_IDS = { five_hour: "5h", "5h": "5h", weekly: "week", week: "week", daily: "day" };

export function mount(_section, el, capy) {
  const { meter, heading, empty, h, fmtUntil, fmtPct, icon, glyph, line, muted, strong, railBox, toneFor, render: put } = capy.kit;
  let data = capy.storage.get("last", null);
  let loading = false;
  let error = "";
  const L = capy.t;
  const WINDOW_LABELS = { "5h": "5h", week: L("Semanal", "Weekly"), day: L("Diario", "Daily") };
  const windowLabel = (w) => WINDOW_LABELS[WINDOW_IDS[w] ?? w] ?? w ?? "";

  function actions() {
    capy.section.setActions([{ icon: "refresh", title: loading ? L("Actualizando…", "Refreshing…") : L("Actualizar ahora", "Refresh now"), active: loading, run: () => refresh(true) }]);
  }

  const reset = (at) => (at ? ` · ${L("se reinicia en", "resets in")} ${fmtUntil(at)}` : "");
  const quotaMeter = (label, q, mark = null) => q && meter({ label, icon: mark, value: q.pct / 100, text: `${fmtPct(q.pct)}${reset(q.resetsAt)}`, title: q.resetsAt ? `${L("Se reinicia", "Resets")} ${new Date(q.resetsAt).toLocaleString()}` : null });
  const note = (text) => h("p", { class: "ck-empty" }, text);

  function claudeBlock(c) {
    if (!c?.installed) return null;
    const q = c.quota ?? {};
    const out = [heading(icon("claude", 14), "Claude Code", q.plan ? h("span", { style: { color: "var(--fg-muted)", fontWeight: "normal" } }, q.plan) : null)];
    if (q.fiveHour || q.sevenDay) {
      out.push(quotaMeter(L("Sesión 5h", "5h session"), q.fiveHour, glyph("clock", 13)), ...[[L("Semanal", "Weekly"), q.sevenDay], [L("Semanal Opus", "Weekly Opus"), q.sevenDayOpus], [L("Semanal Sonnet", "Weekly Sonnet"), q.sevenDaySonnet]].map(([label, w]) => quotaMeter(label, w, glyph("calendar", 13))));
    } else if (q.error && !q.disabled) {
      out.push(note(q.missingCli ? L("No se encontró el CLI claude.", "The claude CLI was not found.") : `${L("Cuota no disponible", "Quota unavailable")}: ${q.error}`));
    }
    if (c.window?.messages) out.push(note(L(`Bloque actual: ${c.window.messages} mensajes · semana: ${c.week.messages}`, `Current block: ${c.window.messages} messages · week: ${c.week.messages}`)));
    return out;
  }

  function antigravityBlock(a) {
    if (!a?.installed) return null;
    const out = [heading(icon("antigravity", 14), "Antigravity", a.conversations ? h("span", { style: { color: "var(--fg-muted)", fontWeight: "normal" } }, `${a.conversations} convs`) : null)];
    const groups = a.quota?.groups ?? [];
    for (const g of groups) for (const w of g.windows) out.push(quotaMeter(`${g.name} ${windowLabel(w.window)}`.trim(), w, modelMark(g.name)));
    if (!groups.length && a.quota?.error && !a.quota.disabled) out.push(note(a.quota.missingCli ? L("No se encontró el CLI agy.", "The agy CLI was not found.") : `${L("Cuota no disponible", "Quota unavailable")}: ${a.quota.error}`));
    return out;
  }

  // Antigravity's third-party group ("Claude and GPT models") is not Claude Code's quota: give it a neutral mark.
  const modelMark = (name) => (/gemini/i.test(name) ? icon("gemini-ai", 13) : /gpt|claude/i.test(name) ? icon("robot", 13) : glyph("gauge", 13));

  const SHORT = { "5h": "5h", week: "wk", day: L("día", "day") };
  const pctText = (q) => (q ? fmtPct(q.pct) : "—");

  /** Summary order, the same for every provider so each column means the same window. */
  const SUMMARY_ORDER = ["5h", "wk"];
  const rank = (k) => (SUMMARY_ORDER.includes(k) ? SUMMARY_ORDER.indexOf(k) : SUMMARY_ORDER.length);

  /** Gemini's windows for the summary ({"5h": q, "wk": q}); other groups only when there is no Gemini group. */
  function agyWindows(a) {
    const out = {};
    const groups = a?.quota?.groups ?? [];
    const gemini = groups.filter((g) => /gemini/i.test(g.name));
    for (const g of gemini.length ? gemini : groups) for (const w of g.windows) {
      const key = SHORT[WINDOW_IDS[w.window] ?? w.window] ?? w.window;
      if (!out[key] || w.pct > out[key].pct) out[key] = w;
    }
    return Object.fromEntries(Object.entries(out).sort(([k1], [k2]) => rank(k1) - rank(k2)));
  }

  function summary(mode) {
    const c = data?.claude?.installed ? data.claude.quota ?? {} : null;
    const a = data?.antigravity?.installed ? agyWindows(data.antigravity) : null;
    if (mode === "rail") {
      const blocks = [];
      const entry = (k, q) => [k, q ? fmtPct(q.pct) : "—", q ? toneFor(q.pct / 100) : null];
      if (c) blocks.push(railBox({ icon: icon("claude", 16), title: "Claude Code", lines: [entry("5h", c.fiveHour), entry("wk", c.sevenDay)] }));
      if (a && Object.keys(a).length) blocks.push(railBox({ icon: icon("antigravity", 16), title: "Antigravity (Gemini)", lines: Object.entries(a).slice(0, 2).map(([k, q]) => entry(k, q)) }));
      return blocks.length ? blocks : railBox({ icon: icon("claude", 16), lines: ["—"] });
    }
    // One line per provider so neither gets clipped in a narrow sidebar.
    const value = (q) => { const el = strong(pctText(q)); const tone = q ? toneFor(q.pct / 100) : null; if (tone) el.classList.add(tone); return el; };
    const lines = [];
    if (c) lines.push(line(icon("claude", 13), muted("5h"), value(c.fiveHour), muted("· wk"), value(c.sevenDay)));
    if (a && Object.keys(a).length) lines.push(line(icon("antigravity", 13), ...Object.entries(a).flatMap(([k, q], i) => [muted(`${i ? "· " : ""}${k}`), value(q)])));
    return lines.length ? lines : empty(error || L("Sin datos de uso.", "No usage data."));
  }

  function render() {
    actions();
    const mode = capy.section.mode;
    if (mode !== "full") return put(el, data ? summary(mode) : mode === "rail" ? railBox({ icon: icon("claude", 16), lines: [loading ? "…" : "—"] }) : empty(loading ? L("Calculando uso…", "Computing usage…") : error || L("Sin datos.", "No data.")));
    if (error && !data) return put(el, empty(error));
    if (!data) return put(el, empty(L("Calculando uso…", "Computing usage…")));
    const blocks = [claudeBlock(data.claude), antigravityBlock(data.antigravity)].filter(Boolean).flat().filter(Boolean);
    put(el, ...(blocks.length ? blocks : [empty(L("No se encontró Claude Code ni Antigravity.", "Neither Claude Code nor Antigravity was found."))]), error ? note(error) : null);
  }

  async function refresh(force = false) {
    if (loading) return;
    loading = true;
    render();
    try {
      const res = await capy.exec(["node", `${capy.dir}/collect.mjs`, ...(force ? ["--force"] : [])]);
      const parsed = JSON.parse(res.stdout || "{}");
      if (parsed.error) throw new Error(parsed.error);
      data = parsed;
      error = "";
      capy.storage.set("last", data);
    } catch (e) {
      error = /no se encontró|not found/.test(String(e)) ? L("Se necesita Node.js para calcular el uso.", "Node.js is needed to compute usage.") : `${L("No se pudo actualizar", "Could not refresh")}: ${e?.message ?? e}`;
    } finally {
      loading = false;
      render();
    }
  }

  render();
  const offMode = capy.section.onMode(render);
  const stop = capy.every(INTERVAL_MS, () => refresh(false));
  return () => { offMode(); stop(); };
}
