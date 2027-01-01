// Listening ports by kind (HTTP, databases, TCP, UDP) with the program that owns each one.
// Sockets of processes we cannot inspect (root services) are counted as "Sys" and hidden.
const INTERVAL_MS = 5000;
const DB_PORTS = new Set([5432, 5433, 3306, 3307, 6379, 6380, 27017, 27018, 9200, 9300, 5984, 8086, 9042, 26257, 1433, 1521, 11211, 8123, 9000, 7687, 2379, 5672, 15672, 9092]);
const DB_NAMES = /postgres|mysql|mariadb|redis|mongo|elastic|clickhouse|cassandra|cockroach|couch|influx|neo4j|memcache|etcd|rabbit|kafka|sqlserver|oracle/i;
const filters = (L) => [
  { id: "all", label: L("Todos", "All") },
  { id: "http", label: "HTTP", title: L("Responden HTTP: clic para abrir en el navegador", "Answer HTTP: click to open in the browser") },
  { id: "db", label: "DB", title: L("Bases de datos y colas conocidas", "Known databases and queues") },
  { id: "tcp", label: "TCP" },
  { id: "udp", label: "UDP" },
];
const FALLBACK_ICONS = { "Claude Code": "claude", Docker: "docker", node: "nodejs", python3: "python", python: "python", Java: "java", Rust: "rust", Erlang: "erlang", Gradle: "gradle" };

const isDb = (p) => DB_PORTS.has(p.port) || DB_NAMES.test(p.name) || DB_NAMES.test(p.program);
const BIND_LABELS = { local: "localhost", any: "0.0.0.0", ip: "IP" };
// "ip" means one specific interface (LAN, VPN, Docker bridge…): show which one instead of a bare label.
const bindLabel = (p) => (p.bind === "ip" && p.addr ? p.addr : BIND_LABELS[p.bind] ?? p.bind);
const bindHelp = (L) => ({
  local: L("solo accesible desde este equipo", "reachable only from this machine"),
  any: L("accesible desde todas las interfaces de red", "reachable from every network interface"),
  ip: L("accesible solo por esa interfaz de red", "reachable only through that network interface"),
});

export function mount(_section, el, capy) {
  const { chip, chips, tabs, row, tag, appIcon, icon, glyph, railBox, empty, render: put } = capy.kit;
  let filter = capy.storage.get("filter", "http");
  let showSystem = capy.storage.get("showSystem", false);
  let ports = null;
  const L = capy.t;
  const FILTERS = filters(L);
  const BIND_HELP = bindHelp(L);

  function actions(systemCount) {
    const web = { icon: "globe", label: "Web", title: L("Abrir una página o un puerto HTTP: en un panel o en tu navegador", "Open a page or an HTTP port: in a panel or in your browser"), run: () => capy.openWebLauncher() };
    capy.section.setActions([...(capy.canOpenWebLauncher() ? [web] : []), ...(systemCount ? [{ label: `Sys ${systemCount}`, title: showSystem ? L("Ocultar puertos del sistema", "Hide system ports") : L("Mostrar puertos del sistema (procesos de otros usuarios o root)", "Show system ports (processes of other users or root)"), active: showSystem, run: () => { showSystem = !showSystem; capy.storage.set("showSystem", showSystem); render(); } }] : [])]);
  }

  function pick(id) {
    filter = id;
    capy.storage.set("filter", id);
    render();
  }

  const matches = (p) => filter === "all" || (filter === "http" ? p.http : filter === "db" ? isDb(p) : p.proto === filter);
  const open = (p) => (p.http ? () => capy.openUrl(`http://localhost:${p.port}`) : null);
  const iconOf = (p, size) => (p.http && !p.program ? icon("http", size) : appIcon(p.program, p.http ? "http" : isDb(p) ? "database" : FALLBACK_ICONS[p.name] ?? "console", size, p.name));
  // A TCP server of this machine reachable on loopback can go out through Tailscale or Cloudflare.
  // Only what a tunnel reaches on loopback: 127.0.0.1, ::1 or every interface.
  const LOOPBACK = new Set(["127.0.0.1", "::1", "0.0.0.0", "::"]);
  const exposable = (p) => p.proto === "tcp" && p.pid && (p.bind === "any" || LOOPBACK.has(p.addr)) && capy.canExpose?.();
  let exposed = new Map();
  const exposedTag = (p) => {
    const e = exposed.get(p.port);
    return e ? [{ text: tag(L("expuesto", "exposed"), e.protected === false ? "warn" : "accent") }] : [];
  };
  const exposeAction = (p) => ({ glyph: "share", title: L("Exponer el puerto (Tailscale, Cloudflare)…", "Expose the port (Tailscale, Cloudflare)…"), run: () => capy.openExpose({ port: p.port, bind: p.bind, addr: p.addr, name: p.name }) });
  const panelAction = (p) => ({ glyph: "panel", title: L("Abrir en un panel", "Open in a panel"), run: () => capy.openPanel(`http://localhost:${p.port}`) });
  const describe = (p) => `${p.proto.toUpperCase()} :${p.port} · ${bindLabel(p)} (${BIND_HELP[p.bind] ?? p.bind})\n${p.name || L("proceso del sistema", "system process")}${p.pid ? ` (pid ${p.pid})` : ""}${p.http ? `\n${L("Clic: abrir", "Click: open")} http://localhost:${p.port}` : ""}`;

  function render() {
    const mode = capy.section.mode;
    if (!ports) return put(el, mode === "rail" ? railBox({ icon: glyph("globe"), lines: ["…"] }) : empty(L("Buscando puertos…", "Looking for ports…")));
    const systemCount = ports.filter((p) => !p.pid).length;
    const visible = ports.filter((p) => showSystem || p.pid);
    const http = visible.filter((p) => p.http);
    const shown = visible.filter(matches);
    capy.section.setBadge(`(${mode === "full" ? shown.length : http.length})`);
    actions(systemCount);
    if (mode === "rail") return put(el, railBox({ icon: glyph("globe"), title: http.map((p) => `:${p.port} ${p.name}`).join("\n") || L("Ningún servidor HTTP", "No HTTP server"), lines: http.length ? http.slice(0, 3).map((p) => `:${p.port}`).concat(http.length > 3 ? [`+${http.length - 3}`] : []) : ["—"] }));
    if (mode === "compact") {
      if (!http.length) return put(el, empty(L("Ningún servidor HTTP.", "No HTTP server.")));
      return put(el, chips(...http.map((p) => chip({ text: `:${p.port}`, icon: iconOf(p, 12), title: describe(p), onClick: open(p) }))));
    }
    put(el,
      tabs(FILTERS, filter, pick),
      ...(shown.length
        ? shown.map((p) => row({
          icon: iconOf(p, 14),
          label: `:${p.port}`,
          mono: true,
          title: describe(p),
          dim: !p.pid,
          onClick: open(p),
          actions: [...(p.http && capy.canOpenPanel?.() ? [panelAction(p)] : []), ...(exposable(p) ? [exposeAction(p)] : [])],
          cells: [
            ...exposedTag(p),
            { text: p.name || L("sistema", "system") },
            { text: p.http ? tag("HTTP", "accent") : isDb(p) ? tag("DB", "ok") : tag(p.proto.toUpperCase()) },
            { text: tag(bindLabel(p)) },
          ],
        }))
        : [empty(filter === "all" ? L("Ningún puerto en escucha.", "No listening port.") : L("Ningún puerto de este tipo.", "No port of this kind."))]),
    );
  }

  render();
  const offMode = capy.section.onMode(render);
  // Sampled by the machine of the space and pushed only when the list changes.
  const stop = capy.watch("ports", { system: "ports", every: INTERVAL_MS }, ({ value, error }) => {
    if (error) return console.warn(`[${capy.id}]`, error);
    ports = value;
    render();
    // Which of them go out through a tunnel (that call also closes tunnels whose server stopped).
    if (capy.canExpose?.()) capy.exposedPorts().then((list) => { exposed = new Map(list.map((e) => [e.port, e])); render(); }).catch(() => {});
  });
  return () => { offMode(); stop(); };
}
