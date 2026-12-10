// CPU, RAM and the applications using them, grouped by the program that launched each process.
// Percentages are of the whole machine (all cores), like the CPU meter.
import { DF_ARGV, diskLabel, fullest, parseDf, pickDisks } from "./disks.js";

const FALLBACK_ICONS = { "Claude Code": "claude", Antigravity: "antigravity", Rust: "rust", Docker: "docker", Java: "java", node: "nodejs", python3: "python", python: "python", Gemini: "gemini-ai", Gradle: "gradle", Erlang: "erlang", Chrome: "chrome", go: "go", WebKit: "console" };
const VISIBLE = 10;
const INTERVAL_MS = 2000;
const MIN_RSS = 8 * 1024 * 1024;
const DISK_INTERVAL_MS = 30_000;
const COMPACT_DISK_MIN_PX = 230;

export function mount(_section, el, capy) {
  const { meter, miniMeters, railBox, toneFor, glyph, row, appIcon, fmtBytes, fmtPct, empty, render: put } = capy.kit;
  let sort = capy.storage.get("mode", "ram");
  let last = null;
  let disks = [];
  const L = capy.t;

  function setSort(next) {
    sort = next;
    capy.storage.set("mode", sort);
    actions();
    render();
  }

  function actions() {
    capy.section.setActions([
      { label: "RAM", title: L("Ordenar por memoria", "Sort by memory"), active: sort === "ram", run: () => setSort("ram") },
      { label: "CPU", title: L("Ordenar por CPU", "Sort by CPU"), active: sort === "cpu", run: () => setSort("cpu") },
    ]);
  }

  const share = (cpu) => cpu / Math.max(1, last.cores);
  const diskTitle = (d) => `${d.target} (${d.fstype}, ${d.source})\n${L(`${fmtBytes(d.used)} usados de ${fmtBytes(d.size)} · ${fmtBytes(d.avail)} libres`, `${fmtBytes(d.used)} used of ${fmtBytes(d.size)} · ${fmtBytes(d.avail)} free`)}`;

  function render() {
    const mode = capy.section.mode;
    if (!last) return put(el, mode === "rail" ? railBox({ icon: glyph("cpu"), lines: ["…"] }) : empty(L("Leyendo /proc…", "Reading /proc…")));
    const s = last;
    const ram = s.mem_total ? s.mem_used / s.mem_total : 0;
    const top = fullest(disks);
    if (mode === "rail") {
      return put(el, railBox({ icon: glyph("cpu"), title: `CPU ${fmtPct(s.cpu, 1)} · RAM ${fmtBytes(s.mem_used)} / ${fmtBytes(s.mem_total)}`, lines: [["C", fmtPct(s.cpu), toneFor(s.cpu / 100)], ["R", fmtPct(ram * 100), toneFor(ram)], ...(top ? [["D", fmtPct(top.share * 100), toneFor(top.share)]] : [])] }));
    }
    if (mode === "compact") {
      return put(el, miniMeters([
        { label: "CPU", value: s.cpu / 100, text: fmtPct(s.cpu, 1), title: L(`${s.cores} núcleos`, `${s.cores} cores`) },
        { label: "RAM", value: ram, text: fmtPct(ram * 100), title: `${fmtBytes(s.mem_used)} / ${fmtBytes(s.mem_total)}` },
        // A third meter only fits when the sidebar is wide enough; the rail and full modes always show the disk.
        top && el.clientWidth >= COMPACT_DISK_MIN_PX ? { label: L("Disco", "Disk"), value: top.share, text: fmtPct(top.share * 100), title: diskTitle(top) } : null,
      ].filter(Boolean)));
    }
    const sorted = s.groups.filter((g) => g.mem >= MIN_RSS || g.cpu >= 1).sort(sort === "cpu" ? (a, b) => b.cpu - a.cpu : (a, b) => b.mem - a.mem).slice(0, VISIBLE);
    put(el,
      meter({ label: "CPU", value: s.cpu / 100, text: fmtPct(s.cpu), title: L(`${s.cores} núcleos`, `${s.cores} cores`) }),
      meter({ label: "RAM", value: ram, text: `${fmtBytes(s.mem_used)} / ${fmtBytes(s.mem_total)} (${fmtPct(ram * 100)})` }),
      s.swap_used > 64 * 1024 * 1024 ? meter({ label: "Swap", value: s.swap_used / s.swap_total, text: `${fmtBytes(s.swap_used)} / ${fmtBytes(s.swap_total)}` }) : null,
      ...disks.map((d) => meter({ label: diskLabel(d.target), value: d.share, text: `${fmtBytes(d.used)} / ${fmtBytes(d.size)} (${fmtPct(d.share * 100)})`, title: diskTitle(d) })),
      ...sorted.map((g) => {
        const cpu = share(g.cpu);
        return row({
          icon: appIcon(g.program, FALLBACK_ICONS[g.name] ?? "console", 16, g.name),
          label: g.name,
          count: g.count > 1 ? `+${g.count - 1}` : null,
          title: L(
            `${g.name}: ${g.count} proceso${g.count === 1 ? "" : "s"} (${g.program})\nMemoria ${fmtBytes(g.mem)} (PSS, compartida repartida) · RSS ${fmtBytes(g.rss)}\nCPU ${fmtPct(g.cpu, 1)} de un núcleo`,
            `${g.name}: ${g.count} process${g.count === 1 ? "" : "es"} (${g.program})\nMemory ${fmtBytes(g.mem)} (PSS, shared pages split) · RSS ${fmtBytes(g.rss)}\nCPU ${fmtPct(g.cpu, 1)} of one core`,
          ),
          cells: [
            { text: fmtPct(cpu, cpu < 10 ? 1 : 0), width: 40, tone: cpu >= 50 ? "warn" : null, strong: sort === "cpu" },
            { text: fmtBytes(g.mem), width: 42, strong: sort === "ram" },
          ],
        });
      }),
    );
  }

  actions();
  render();
  const offMode = capy.section.onMode(render);
  // Sampled by the machine of the space and pushed when it changes.
  const stop = capy.watch("snapshot", { system: "snapshot", every: INTERVAL_MS }, ({ value, error }) => {
    if (error) return console.warn(`[${capy.id}]`, error);
    last = value;
    render();
  });
  // Filesystems change slowly: a separate, slower watch. df exits 1 when one mount is unreadable but still
  // prints the rest, so stdout is parsed whatever the code; without GNU df (BusyBox) it is empty and no meter shows.
  const stopDisks = capy.watch("disks", { exec: DF_ARGV, every: DISK_INTERVAL_MS }, ({ value }) => {
    const next = pickDisks(parseDf(value?.stdout));
    if (JSON.stringify(next) === JSON.stringify(disks)) return;
    disks = next;
    render();
  });
  return () => { offMode(); stop(); stopDisks(); };
}
