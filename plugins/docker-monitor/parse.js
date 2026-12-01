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

const NO_PROJECT = "sin proyecto";

/** Containers (from `docker ps -a`) + stats → groups by compose project, busiest first. */
export function groupContainers(ps, stats) {
  const byName = new Map(stats.map((s) => [s.Name, s]));
  const groups = new Map();
  for (const c of ps) {
    const name = String(c.Names ?? "").split(",")[0];
    const project = parseLabels(c.Labels)["com.docker.compose.project"] || NO_PROJECT;
    const stat = byName.get(name);
    const running = c.State === "running";
    const container = {
      name,
      image: c.Image ?? "",
      state: c.State ?? "",
      status: c.Status ?? "",
      running,
      cpu: stat ? parseFloat(stat.CPUPerc) || 0 : 0,
      mem: stat ? parseSize(String(stat.MemUsage ?? "").split("/")[0]) : 0,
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
