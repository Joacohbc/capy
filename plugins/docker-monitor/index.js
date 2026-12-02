// Docker containers grouped by compose project. Clicking a container opens a card with its
// ports, memory against its limit, a CPU history, and Logs / Shell / Restart / Stop / Remove.
// CPU is a share of the whole machine (docker reports it per core).
import { NO_PROJECT, PS_FORMAT, groupContainers, parseLines } from "./parse.js";

const INTERVAL_MS = 10_000;
const HISTORY = 30;
const SHELL = "command -v bash >/dev/null 2>&1 && exec bash || exec sh";

export function mount(_section, el, capy) {
  const { row, empty, fmtBytes, icon, railBox, toneFor, line, muted, strong, h, button, sparkline, meter, render: put } = capy.kit;
  let onlyRunning = capy.storage.get("onlyRunning", true);
  let expanded = new Set(capy.storage.get("expanded", []));
  let selected = null;
  let groups = null;
  let cores = null;
  let lastStats = [];
  let error = "";
  let busy = "";
  const history = new Map();
  const L = capy.t;

  function actions() {
    capy.section.setActions([
      { label: "Running", title: L("Solo proyectos con contenedores corriendo", "Only projects with running containers"), active: onlyRunning, run: () => setFilter(true) },
      { label: L("Todos", "All"), title: L("Todos los contenedores", "All containers"), active: !onlyRunning, run: () => setFilter(false) },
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

  const pct = (cpu) => `${cpu.toFixed(cpu < 10 ? 1 : 0)}%`;
  const usage = (cpu, mem) => `${pct(cpu)} · ${fmtBytes(mem)}`;
  const totals = () => (groups ?? []).reduce((t, g) => ({ cpu: t.cpu + g.cpu, mem: t.mem + g.mem, running: t.running + g.running, all: t.all + g.containers.length }), { cpu: 0, mem: 0, running: 0, all: 0 });
  const shortName = (c, project) => (project !== NO_PROJECT && c.service ? c.service : c.name);

  async function run(label, argv, after = true) {
    busy = label;
    render();
    try {
      const res = await capy.exec(argv);
      if (res.code !== 0) capy.notice(res.stderr.trim().split("\n").pop() || `${argv.join(" ")} ${L("falló", "failed")}`);
    } catch (e) {
      capy.notice(String(e?.message ?? e));
    } finally {
      busy = "";
      if (after) await refresh();
      else render();
    }
  }

  async function confirmRun(message, detail, action, label, argv) {
    if (await capy.confirm({ message, detail, action })) run(label, argv);
  }

  function card(c) {
    const cpuHistory = history.get(c.name) ?? [];
    const memShare = c.memLimit ? c.mem / c.memLimit : 0;
    const disabled = !!busy;
    return h("div", { class: "ck-card", onclick: (e) => e.stopPropagation() },
      h("div", { class: "ck-card-row" }, muted("imagen"), h("span", { class: "grow", title: c.image }, c.image)),
      h("div", { class: "ck-card-row" }, c.ports.length ? strong(c.ports.join(" ")) : muted(L("sin puertos", "no ports")), h("span", { class: "grow ck-muted", title: c.status }, `· ${c.status}`)),
      c.running ? h("div", { class: "ck-card-row" }, muted("RAM"), meterBar(memShare), muted(c.memLimit ? `${Math.round(memShare * 100)}% ${L("de", "of")} ${fmtBytes(c.memLimit)}` : fmtBytes(c.mem))) : null,
      c.running ? h("div", { class: "ck-card-row" }, muted("CPU"), sparkline(cpuHistory, { width: 90, height: 14, max: Math.max(5, ...cpuHistory) }), h("span", { class: "grow" }), muted(`${c.pids} pids`)) : null,
      h("div", { class: "ck-card-actions" },
        button({ text: "Logs", title: L("docker logs -f en una terminal", "docker logs -f in a terminal"), onClick: () => capy.terminal.open({ argv: ["docker", "logs", "-f", "--tail", "200", c.name], name: `logs ${c.name}` }) }),
        button({ text: "Shell", title: L("docker exec -it … bash (o sh)", "docker exec -it … bash (or sh)"), disabled: !c.running, onClick: () => capy.terminal.open({ argv: ["docker", "exec", "-it", c.name, "sh", "-c", SHELL], name: `shell ${c.name}` }) }),
        button({ text: busy === "restart" ? L("Reiniciando…", "Restarting…") : "Restart", disabled: disabled || !c.running, onClick: () => run("restart", ["docker", "restart", c.name]) }),
        c.running
          ? button({ text: busy === "stop" ? L("Deteniendo…", "Stopping…") : "Stop", tone: "danger", disabled, onClick: () => confirmRun(L(`¿Detener «${c.name}»?`, `Stop “${c.name}”?`), L("El contenedor deja de responder hasta que lo vuelvas a iniciar.", "The container stops answering until you start it again."), L("Detener", "Stop"), "stop", ["docker", "stop", c.name]) })
          : button({ text: busy === "start" ? L("Iniciando…", "Starting…") : "Start", disabled, onClick: () => run("start", ["docker", "start", c.name]) }),
        button({ text: "Remove", tone: "danger", disabled: disabled || c.running, title: c.running ? L("Detén el contenedor antes de borrarlo", "Stop the container before removing it") : "docker rm", onClick: () => confirmRun(L(`¿Borrar el contenedor «${c.name}»?`, `Remove the container “${c.name}”?`), L("Se pierde lo que no esté en un volumen. Esta acción no se puede deshacer.", "Anything not in a volume is lost. This cannot be undone."), L("Borrar", "Remove"), "remove", ["docker", "rm", c.name]) }),
      ),
    );
  }

  function meterBar(share) {
    const node = meter({ label: "", value: share }).lastChild;
    return node;
  }

  function render() {
    const mode = capy.section.mode;
    if (error) {
      capy.section.setBadge("");
      return put(el, mode === "rail" ? railBox({ icon: icon("docker", 16), lines: ["—"], title: error }) : empty(error));
    }
    if (!groups) return put(el, mode === "rail" ? railBox({ icon: icon("docker", 16), lines: ["…"] }) : empty(L("Consultando docker…", "Querying docker…")));
    const t = totals();
    capy.section.setBadge(`(${t.running}/${t.all})`);
    if (mode === "rail") return put(el, railBox({ icon: icon("docker", 16), title: `${t.running}/${t.all} ${L("contenedores", "containers")} · CPU ${pct(t.cpu)} · RAM ${fmtBytes(t.mem)}`, lines: [["▶", `${t.running}`], ["C", pct(t.cpu), toneFor(t.cpu / 100)], ["R", fmtBytes(t.mem)]] }));
    if (mode === "compact") return put(el, line(icon("docker", 14), muted("CPU"), strong(pct(t.cpu)), muted("·"), muted("RAM"), strong(fmtBytes(t.mem))));
    const shown = groups.filter((g) => !onlyRunning || g.running);
    if (!shown.length) return put(el, empty(onlyRunning ? L("Ningún contenedor corriendo.", "No running container.") : L("No hay contenedores.", "No containers.")));
    const rows = [];
    for (const g of shown) {
      const open = expanded.has(g.project);
      rows.push(row({ label: `${open ? "▾" : "▸"} ${g.project === NO_PROJECT ? L("sin proyecto", "no project") : g.project} (${g.running}/${g.containers.length})`, cells: [{ text: usage(g.cpu, g.mem), strong: true }], onClick: () => toggle(g.project) }));
      if (!open) continue;
      for (const c of g.containers.filter((c) => !onlyRunning || c.running)) {
        const isSelected = selected === c.name;
        rows.push(row({
          icon: h("span", { class: `ck-dot${c.running ? " ok" : ""}` }),
          label: shortName(c, g.project),
          indent: 1,
          dim: !c.running,
          active: isSelected,
          title: `${c.name}\n${c.image}\n${c.status}\nClic: detalles y acciones`,
          cells: [{ text: c.running ? usage(c.cpu, c.mem) : c.state }],
          onClick: () => { selected = isSelected ? null : c.name; render(); },
        }));
        if (isSelected) rows.push(card(c));
      }
    }
    put(el, ...rows);
  }

  async function refresh() {
    try {
      if (cores == null) {
        const info = await capy.exec(["docker", "info", "--format", "{{.NCPU}}"]);
        cores = Number(info.stdout.trim()) || 1;
      }
      const ps = await capy.exec(["docker", "ps", "-a", "--format", PS_FORMAT]);
      if (ps.code !== 0) throw new Error(ps.stderr.trim().split("\n").pop() || L("docker ps falló", "docker ps failed"));
      const containers = parseLines(ps.stdout);
      // Paint the list before `docker stats`, which samples for ~2 s and is slower on small hosts.
      if (groups === null) {
        groups = groupContainers(containers, lastStats, cores);
        error = "";
        render();
      }
      const anyRunning = containers.some((c) => c.State === "running");
      if (!anyRunning) lastStats = [];
      else {
        // A slow or failed sample keeps the previous numbers instead of blanking them to 0.
        const stats = await capy.exec(["docker", "stats", "--no-stream", "--format", "{{json .}}"]).catch(() => null);
        if (stats?.code === 0) lastStats = parseLines(stats.stdout);
      }
      groups = groupContainers(containers, lastStats, cores);
      const alive = new Set();
      for (const g of groups) for (const c of g.containers) {
        alive.add(c.name);
        if (!c.running) continue;
        const values = [...(history.get(c.name) ?? []), c.cpu].slice(-HISTORY);
        history.set(c.name, values);
      }
      for (const name of history.keys()) if (!alive.has(name)) history.delete(name);
      if (selected && !alive.has(selected)) selected = null;
      error = "";
    } catch (e) {
      error = /no se encontró|not found/i.test(String(e)) ? L("Docker no está instalado.", "Docker is not installed.") : `${L("Docker no responde", "Docker does not answer")}: ${e?.message ?? e}`;
    }
    render();
  }

  actions();
  render();
  const offMode = capy.section.onMode(render);
  const stop = capy.every(INTERVAL_MS, refresh);
  return () => { offMode(); stop(); };
}
