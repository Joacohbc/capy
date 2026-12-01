// Claude Code and Antigravity quota (`claude -p /usage`, `agy -p /usage`, no model turn) plus
// local log totals, collected by collect.mjs in a separate Node process with its own cache.
const INTERVAL_MS = 5 * 60_000;
const WINDOW_LABELS = { five_hour: "5h", "5h": "5h", weekly: "Semanal", week: "Semanal", daily: "Diario" };

export function mount(_section, el, capy) {
  const { meter, heading, empty, h, fmtUntil, fmtPct, render: put } = capy.kit;
  let data = capy.storage.get("last", null);
  let loading = false;
  let error = "";

  function actions() {
    capy.section.setActions([{ icon: "refresh", title: loading ? "Actualizando…" : "Actualizar ahora", active: loading, run: () => refresh(true) }]);
  }

  const reset = (at) => (at ? ` · ↻ ${fmtUntil(at)}` : "");
  const quotaMeter = (label, q) => q && meter({ label, value: q.pct / 100, text: `${fmtPct(q.pct)}${reset(q.resetsAt)}`, title: q.resetsAt ? `Se reinicia ${new Date(q.resetsAt).toLocaleString()}` : null });
  const muted = (text) => h("p", { class: "ck-empty" }, text);

  function claudeBlock(c) {
    if (!c?.installed) return null;
    const q = c.quota ?? {};
    const out = [heading("Claude Code", q.plan ? h("span", { style: { color: "var(--fg-muted)", fontWeight: "normal" } }, q.plan) : null)];
    if (q.fiveHour || q.sevenDay) {
      out.push(quotaMeter("Sesión 5h", q.fiveHour), quotaMeter("Semanal", q.sevenDay), quotaMeter("Semanal Opus", q.sevenDayOpus), quotaMeter("Semanal Sonnet", q.sevenDaySonnet));
    } else if (q.error && !q.disabled) {
      out.push(muted(q.missingCli ? "No se encontró el CLI claude." : `Cuota no disponible: ${q.error}`));
    }
    if (c.window?.messages) out.push(muted(`Bloque actual: ${c.window.messages} mensajes · semana: ${c.week.messages}`));
    return out;
  }

  function antigravityBlock(a) {
    if (!a?.installed) return null;
    const out = [heading("Antigravity", a.conversations ? h("span", { style: { color: "var(--fg-muted)", fontWeight: "normal" } }, `${a.conversations} convs`) : null)];
    const groups = a.quota?.groups ?? [];
    for (const g of groups) for (const w of g.windows) out.push(quotaMeter(`${g.name} ${WINDOW_LABELS[w.window] ?? w.window ?? ""}`.trim(), w));
    if (!groups.length && a.quota?.error && !a.quota.disabled) out.push(muted(a.quota.missingCli ? "No se encontró el CLI agy." : `Cuota no disponible: ${a.quota.error}`));
    return out;
  }

  function render() {
    actions();
    if (error && !data) return put(el, empty(error));
    if (!data) return put(el, empty("Calculando uso…"));
    const blocks = [claudeBlock(data.claude), antigravityBlock(data.antigravity)].filter(Boolean).flat().filter(Boolean);
    put(el, ...(blocks.length ? blocks : [empty("No se encontró Claude Code ni Antigravity.")]), error ? muted(error) : null);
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
      error = /no se encontró/.test(String(e)) ? "Se necesita Node.js para calcular el uso." : `No se pudo actualizar: ${e?.message ?? e}`;
    } finally {
      loading = false;
      render();
    }
  }

  render();
  return capy.every(INTERVAL_MS, () => refresh(false));
}
