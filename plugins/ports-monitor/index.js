// Listening ports by kind (HTTP, databases, TCP, UDP) with the program that owns each one.
// Sockets of processes we cannot inspect (root services) are counted as "Sys" and hidden.
const INTERVAL_MS = 5000;
const DB_PORTS = new Set([5432, 5433, 3306, 3307, 6379, 6380, 27017, 27018, 9200, 9300, 5984, 8086, 9042, 26257, 1433, 1521, 11211, 8123, 9000, 7687, 2379, 5672, 15672, 9092]);
const DB_NAMES = /postgres|mysql|mariadb|redis|mongo|elastic|clickhouse|cassandra|cockroach|couch|influx|neo4j|memcache|etcd|rabbit|kafka|sqlserver|oracle/i;
const FILTERS = [
  { id: "all", label: "All" },
  { id: "http", label: "HTTP", title: "Responden HTTP: clic para abrir en el navegador" },
  { id: "db", label: "DB", title: "Bases de datos y colas conocidas" },
  { id: "tcp", label: "TCP" },
  { id: "udp", label: "UDP" },
];
const FALLBACK_ICONS = { "Claude Code": "claude", Docker: "docker", node: "nodejs", python3: "python", python: "python", Java: "java", Rust: "rust", Erlang: "erlang", Gradle: "gradle" };

const isDb = (p) => DB_PORTS.has(p.port) || DB_NAMES.test(p.name) || DB_NAMES.test(p.program);
const BIND_LABELS = { local: "localhost", any: "0.0.0.0", ip: "IP" };
// "ip" means one specific interface (LAN, VPN, Docker bridge…): show which one instead of a bare label.
const bindLabel = (p) => (p.bind === "ip" && p.addr ? p.addr : BIND_LABELS[p.bind] ?? p.bind);
const BIND_HELP = { local: "solo accesible desde este equipo", any: "accesible desde todas las interfaces de red", ip: "accesible solo por esa interfaz de red" };

export function mount(_section, el, capy) {
  const { chip, chips, tabs, row, tag, appIcon, icon, glyph, railBox, empty, render: put } = capy.kit;
  let filter = capy.storage.get("filter", "http");
  let showSystem = capy.storage.get("showSystem", false);
  let ports = null;

  function actions(systemCount) {
    capy.section.setActions(systemCount ? [{ label: `Sys ${systemCount}`, title: showSystem ? "Ocultar puertos del sistema" : "Mostrar puertos del sistema (procesos de otros usuarios o root)", active: showSystem, run: () => { showSystem = !showSystem; capy.storage.set("showSystem", showSystem); render(); } }] : []);
  }

  function pick(id) {
    filter = id;
    capy.storage.set("filter", id);
    render();
  }

  const matches = (p) => filter === "all" || (filter === "http" ? p.http : filter === "db" ? isDb(p) : p.proto === filter);
  const open = (p) => (p.http ? () => capy.openUrl(`http://localhost:${p.port}`) : null);
  const iconOf = (p, size) => (p.http && !p.program ? icon("http", size) : appIcon(p.program, p.http ? "http" : isDb(p) ? "database" : FALLBACK_ICONS[p.name] ?? "console", size, p.name));
  const describe = (p) => `${p.proto.toUpperCase()} :${p.port} · ${bindLabel(p)} (${BIND_HELP[p.bind] ?? p.bind})\n${p.name || "proceso del sistema"}${p.pid ? ` (pid ${p.pid})` : ""}${p.http ? `\nClic: abrir http://localhost:${p.port}` : ""}`;

  function render() {
    const mode = capy.section.mode;
    if (!ports) return put(el, mode === "rail" ? railBox({ icon: glyph("globe"), lines: ["…"] }) : empty("Buscando puertos…"));
    const systemCount = ports.filter((p) => !p.pid).length;
    const visible = ports.filter((p) => showSystem || p.pid);
    const http = visible.filter((p) => p.http);
    const shown = visible.filter(matches);
    capy.section.setBadge(`(${mode === "full" ? shown.length : http.length})`);
    actions(systemCount);
    if (mode === "rail") return put(el, railBox({ icon: glyph("globe"), title: http.map((p) => `:${p.port} ${p.name}`).join("\n") || "Ningún servidor HTTP", lines: http.length ? http.slice(0, 3).map((p) => `:${p.port}`).concat(http.length > 3 ? [`+${http.length - 3}`] : []) : ["—"] }));
    if (mode === "compact") {
      if (!http.length) return put(el, empty("Ningún servidor HTTP."));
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
          cells: [
            { text: p.name || "sistema" },
            { text: p.http ? tag("HTTP", "accent") : isDb(p) ? tag("DB", "ok") : tag(p.proto.toUpperCase()) },
            { text: tag(bindLabel(p)) },
          ],
        }))
        : [empty(filter === "all" ? "Ningún puerto en escucha." : "Ningún puerto de este tipo.")]),
    );
  }

  render();
  const offMode = capy.section.onMode(render);
  const stop = capy.every(INTERVAL_MS, async () => {
    ports = await capy.system.ports();
    render();
  });
  return () => { offMode(); stop(); };
}
