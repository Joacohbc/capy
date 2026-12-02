// Pure parsing of `docker ps` / `docker stats` JSON lines into compose-project groups.

const UNITS = { b: 1, kb: 1e3, kib: 1024, mb: 1e6, mib: 1024 ** 2, gb: 1e9, gib: 1024 ** 3, tb: 1e12, tib: 1024 ** 4 };

export function parseLines(text) {
  return String(text ?? "")
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean)
    .flatMap((line) => { try { return [JSON.parse(line)]; } catch { return []; } });
}

/** "12.5MiB" → bytes. */
export function parseSize(text) {
  const m = /^([\d.]+)\s*([a-z]+)$/i.exec(String(text ?? "").trim());
  return m ? Number(m[1]) * (UNITS[m[2].toLowerCase()] ?? 0) : 0;
}

export function parseLabels(text) {
  const out = {};
  for (const part of String(text ?? "").split(",")) {
    const i = part.indexOf("=");
    if (i > 0) out[part.slice(0, i)] = part.slice(i + 1);
  }
  return out;
}

/** "0.0.0.0:18080->8080/tcp, [::]:18080->8080/tcp" → ["18080→8080"] (host-published, deduplicated). */
export function parsePorts(text) {
  const out = [];
  for (const m of String(text ?? "").matchAll(/:(\d+)->(\d+)\/(tcp|udp)/g)) {
    const label = m[1] === m[2] ? m[1] : `${m[1]}→${m[2]}`;
    if (!out.includes(label)) out.push(label);
  }
  return out;
}

/**
 * Only the fields `groupContainers` reads. `{{json .}}` makes the docker CLI ask the daemon for
 * container sizes (`size=1`), which walks every layer on disk and can take minutes.
 */
export const PS_FIELDS = ["Names", "Labels", "State", "Image", "Status", "Ports"];
export const PS_FORMAT = `{${PS_FIELDS.map((f) => `"${f}":{{json .${f}}}`).join(",")}}`;

export const NO_PROJECT = "sin proyecto";

/**
 * Containers (from `docker ps -a`) + stats → groups by compose project, busiest first.
 * `cores` turns docker's per-core CPU percentages into a share of the whole machine, so a
 * project never shows more than 100%.
 */
export function groupContainers(ps, stats, cores = 1) {
  const byName = new Map(stats.map((s) => [s.Name, s]));
  const groups = new Map();
  const n = Math.max(1, cores);
  for (const c of ps) {
    const name = String(c.Names ?? "").split(",")[0];
    const labels = parseLabels(c.Labels);
    const project = labels["com.docker.compose.project"] || NO_PROJECT;
    const stat = byName.get(name);
    const running = c.State === "running";
    const [used, limit] = String(stat?.MemUsage ?? "").split("/");
    const container = {
      name,
      service: labels["com.docker.compose.service"] || name,
      image: c.Image ?? "",
      state: c.State ?? "",
      status: c.Status ?? "",
      ports: parsePorts(c.Ports),
      running,
      cpu: stat ? (parseFloat(stat.CPUPerc) || 0) / n : 0,
      mem: stat ? parseSize(used) : 0,
      memLimit: stat ? parseSize(limit) : 0,
      pids: stat ? Number(stat.PIDs) || 0 : 0,
    };
    const g = groups.get(project) ?? { project, containers: [], running: 0, cpu: 0, mem: 0 };
    g.containers.push(container);
    if (running) g.running += 1;
    g.cpu += container.cpu;
    g.mem += container.mem;
    groups.set(project, g);
  }
  const list = [...groups.values()];
  for (const g of list) g.containers.sort((a, b) => Number(b.running) - Number(a.running) || a.name.localeCompare(b.name));
  return list.sort((a, b) => b.running - a.running || b.cpu - a.cpu || a.project.localeCompare(b.project));
}
