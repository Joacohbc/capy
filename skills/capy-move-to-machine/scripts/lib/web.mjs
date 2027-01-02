// The capy-web that goes to the destination: which files, for which machine, and the Space it opens.

import { createHash, randomInt } from "node:crypto";
import { closeSync, openSync, readdirSync, readFileSync, readSync, realpathSync, statSync } from "node:fs";
import { basename, delimiter, dirname, join, resolve } from "node:path";
import { fail } from "./plan.mjs";

const MACHINES = { 62: "x86_64", 183: "aarch64" };
const isFile = (path) => statSync(path, { throwIfNoEntry: false })?.isFile() ?? false;

/** The architecture of a Linux program, from its ELF header; null for anything else. */
export function programArch(path) {
  const head = Buffer.alloc(20);
  const fd = openSync(path, "r");
  try {
    readSync(fd, head, 0, 20, 0);
  } finally {
    closeSync(fd);
  }
  return head.toString("latin1", 0, 4) === "\x7fELF" ? (MACHINES[head.readUInt16LE(18)] ?? null) : null;
}

/** `capy-web`, `capyd` and `dist`: in `from` (a release unpacked, or a build), or the ones installed here. */
export function findBundle(env, from = null) {
  const folders = from ? [from] : [...(env.PATH ?? "").split(delimiter), join(env.HOME ?? "/", ".local/bin")].filter(Boolean);
  const found = folders.find((dir) => isFile(join(dir, "capy-web")));
  if (!found) fail(from ? `there is no capy-web in ${from}` : "capy-web is not installed on this machine: install it, or use --web-from <folder> with capy-web, capyd and dist");
  const real = dirname(realpathSync(join(found, "capy-web")));
  const bin = [resolve(found), real].find((dir) => isFile(join(dir, "capy-web")) && isFile(join(dir, "capyd"))) ?? fail(`there is no capyd next to ${join(real, "capy-web")}`);
  const data = env.XDG_DATA_HOME || join(env.HOME ?? "/", ".local/share");
  const dists = [join(bin, "dist"), join(bin, "../share/capy/dist"), ...(from ? [join(bin, "../../app/dist")] : [join(data, "capy/dist")])];
  const dist = dists.find((dir) => isFile(join(dir, "index.html"))) ?? fail(`the interface of capy-web (dist) was not found next to ${bin}`);
  return { bin, dist };
}

/** Every file below `dir`. A link would be packed without being part of what was approved. */
const regularFiles = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((f) => {
  const path = join(dir, f.name);
  if (f.isDirectory()) return regularFiles(path);
  return f.isFile() ? [path] : fail(`${path} is not a regular file`);
});

/** What identifies a bundle: the user approves this content, and it is installed once per content. */
export function describeBundle({ bin, dist }) {
  const files = regularFiles(dist).sort();
  const hash = createHash("sha256");
  let bytes = 0;
  for (const [name, path] of [["capy-web", join(bin, "capy-web")], ["capyd", join(bin, "capyd")], ...files.map((f) => [f.slice(dist.length), f])]) {
    const content = readFileSync(path);
    bytes += content.length;
    hash.update(`${name}\0`).update(createHash("sha256").update(content).digest());
  }
  return { bin, dist, bytes, arch: programArch(join(bin, "capy-web")), hash: hash.digest("hex").slice(0, 32) };
}

export const packArgs = ({ bin, dist }, out) => ["tar", "-czhf", out, "-C", bin, "capy-web", "capyd", "-C", dirname(dist), basename(dist)];

export const spaceId = (id) => `delegate-${id}`;

/** The stored Space (D41) whose terminal resumes the agent when it is first opened. */
export function spaceFile({ id, dir, command }) {
  const panel = { type: "panel", id: `p-${id}`, kind: "terminal", state: { cwd: dir, run: command, keepOpen: true } };
  const space = { id: spaceId(id), name: basename(dir), cwd: dir, tabs: [{ id: `t-${id}`, title: null, tree: panel, focus: panel.id, zoom: false }], activeTab: `t-${id}`, mru: [], explorer: [] };
  return JSON.stringify({ id: space.id, rev: 1, savedUnix: 0, json: JSON.stringify(space), deleted: false });
}

/**
 * A port of this machine for the tunnel, given the text of /proc/net/tcp and tcp6. Random, and never
 * the destination's choice: its page would share the browser origin, and so the stored key, of
 * whatever this machine serves on that port, such as its own capy-web.
 */
export function freePort(tables, wanted = randomInt(20000, 30000)) {
  const busy = new Set(tables.split("\n").map((l) => l.trim().split(/\s+/)).filter((f) => f[3] === "0A").map((f) => parseInt(f[1].split(":").at(-1), 16)));
  let port = wanted;
  while (busy.has(port)) port++;
  return port;
}
