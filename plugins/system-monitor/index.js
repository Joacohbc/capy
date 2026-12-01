// CPU, RAM and the applications using them, grouped by the program that launched each process.
const ICONS = { "Claude Code": "claude", Rust: "rust", Docker: "docker", Java: "java", node: "nodejs", python3: "python", python: "python", Gemini: "gemini-ai", Gradle: "gradle", Erlang: "erlang", Chrome: "chrome", go: "go" };
const VISIBLE = 8;
const INTERVAL_MS = 2000;
const MIN_RSS = 8 * 1024 * 1024;

export function mount(_section, el, capy) {
  const { meter, row, icon, fmtBytes, fmtPct, empty, render: put } = capy.kit;
  let mode = capy.storage.get("mode", "ram");
  let last = null;

  function setMode(next) {
    mode = next;
    capy.storage.set("mode", mode);
    actions();
    render();
  }

  function actions() {
    capy.section.setActions([
      { label: "RAM", title: "Ordenar por memoria", active: mode === "ram", run: () => setMode("ram") },
      { label: "CPU", title: "Ordenar por CPU", active: mode === "cpu", run: () => setMode("cpu") },
    ]);
  }

  function render() {
    if (!last) return put(el, empty("Leyendo /proc…"));
    const s = last;
    const ram = s.mem_total ? s.mem_used / s.mem_total : 0;
    const sorted = s.groups.filter((g) => g.rss >= MIN_RSS || g.cpu >= 1).sort(mode === "cpu" ? (a, b) => b.cpu - a.cpu : (a, b) => b.rss - a.rss).slice(0, VISIBLE);
    put(el,
      meter({ label: "CPU", value: s.cpu / 100, text: fmtPct(s.cpu), title: `${s.cores} núcleos` }),
      meter({ label: "RAM", value: ram, text: `${fmtBytes(s.mem_used)} / ${fmtBytes(s.mem_total)} (${fmtPct(ram * 100)})` }),
      s.swap_used > 64 * 1024 * 1024 ? meter({ label: "Swap", value: s.swap_used / s.swap_total, text: `${fmtBytes(s.swap_used)} / ${fmtBytes(s.swap_total)}` }) : null,
      ...sorted.map((g) =>
        row({
          icon: ICONS[g.name] ? icon(ICONS[g.name]) : null,
          label: g.name,
          count: g.count > 1 ? `+${g.count - 1}` : null,
          title: `${g.name}: ${g.count} proceso${g.count === 1 ? "" : "s"}`,
          cells: [
            { text: fmtPct(g.cpu, g.cpu < 10 ? 1 : 0), width: 46, tone: g.cpu >= 100 ? "warn" : null, strong: mode === "cpu" },
            { text: fmtBytes(g.rss), width: 42, strong: mode === "ram" },
          ],
        }),
      ),
    );
  }

  actions();
  render();
  return capy.every(INTERVAL_MS, async () => {
    last = await capy.system.snapshot();
    render();
  });
}
