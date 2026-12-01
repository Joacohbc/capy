// Docker containers grouped by compose project, with CPU and memory; clicking a container
// follows its logs in a terminal.
import { groupContainers, parseLines } from "./parse.js";

const INTERVAL_MS = 10_000;

export function mount(_section, el, capy) {
  const { row, empty, fmtBytes, render: put } = capy.kit;
  let onlyRunning = capy.storage.get("onlyRunning", true);
  let expanded = new Set(capy.storage.get("expanded", []));
  let groups = null;
  let error = "";

  function actions() {
    capy.section.setActions([
      { label: "Running", title: "Solo proyectos con contenedores corriendo", active: onlyRunning, run: () => setFilter(true) },
      { label: "Todos", title: "Todos los contenedores", active: !onlyRunning, run: () => setFilter(false) },
    ]);
  }

  function setFilter(value) {
    onlyRunning = value;
    capy.storage.set("onlyRunning", value);
    actions();
    render();
  }

  function toggle(project) {
    if (expanded.has(project)) expanded.delete(project);
    else expanded.add(project);
    capy.storage.set("expanded", [...expanded].slice(-50));
    render();
  }

  const usage = (cpu, mem) => `${cpu.toFixed(cpu < 10 ? 1 : 0)}% · ${fmtBytes(mem)}`;

  function render() {
    if (error) return put(el, empty(error));
    if (!groups) return put(el, empty("Consultando docker…"));
    const total = groups.reduce((n, g) => n + g.containers.length, 0);
    const running = groups.reduce((n, g) => n + g.running, 0);
    capy.section.setBadge(`(${running}/${total})`);
    const shown = groups.filter((g) => !onlyRunning || g.running);
    if (!shown.length) return put(el, empty(onlyRunning ? "Ningún contenedor corriendo." : "No hay contenedores."));
    const rows = [];
    for (const g of shown) {
      const open = expanded.has(g.project);
      rows.push(row({ label: `${open ? "▾" : "▸"} ${g.project} (${g.running}/${g.containers.length})`, cells: [{ text: usage(g.cpu, g.mem), strong: true }], onClick: () => toggle(g.project) }));
      if (!open) continue;
      for (const c of g.containers.filter((c) => !onlyRunning || c.running)) {
        rows.push(row({
          label: c.name,
          indent: 1,
          dim: !c.running,
          title: `${c.image}\n${c.status}\nClic: ver logs en una terminal`,
          cells: [{ text: c.running ? usage(c.cpu, c.mem) : c.state }],
          onClick: () => capy.terminal.open({ argv: ["docker", "logs", "-f", "--tail", "200", c.name], name: `logs ${c.name}` }),
        }));
      }
    }
    put(el, ...rows);
  }

  async function refresh() {
    try {
      const ps = await capy.exec(["docker", "ps", "-a", "--format", "{{json .}}"]);
      if (ps.code !== 0) throw new Error(ps.stderr.trim().split("\n").pop() || "docker ps falló");
      const containers = parseLines(ps.stdout);
      const anyRunning = containers.some((c) => c.State === "running");
      const stats = anyRunning ? await capy.exec(["docker", "stats", "--no-stream", "--format", "{{json .}}"]) : { stdout: "" };
      groups = groupContainers(containers, parseLines(stats.stdout));
      error = "";
    } catch (e) {
      error = /no se encontró/.test(String(e)) ? "Docker no está instalado." : `Docker no responde: ${e?.message ?? e}`;
      capy.section.setBadge("");
    }
    render();
  }

  actions();
  render();
  return capy.every(INTERVAL_MS, refresh);
}
