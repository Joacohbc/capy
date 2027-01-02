// Runs the shell scripts of the skill on this machine or on the SSH host, and moves files between
// them. Everything is `argv`; what reaches the remote login shell is quoted.

import { spawnSync } from "node:child_process";
import { closeSync, fstatSync, mkdirSync, openSync, readFileSync, readSync, statfsSync } from "node:fs";
import { dirname, join } from "node:path";
import { commandLine, fail, size } from "./plan.mjs";

const SCRIPTS = join(import.meta.dirname, "..");
const script = (name) => readFileSync(join(SCRIPTS, name));

const MAX_OUTPUT = 64 * 1024 * 1024;
const SSH_FAILED = 255;

/** `key=value` lines; a key that repeats keeps its first value, and `list(key)` gives them all. */
export function parseOutput(text) {
  const pairs = text.split("\n").filter((l) => l.includes("=")).map((l) => [l.slice(0, l.indexOf("=")), l.slice(l.indexOf("=") + 1)]);
  const out = Object.fromEntries([...pairs].reverse());
  Object.defineProperty(out, "list", { value: (key) => pairs.filter(([k]) => k === key).map(([, v]) => v) });
  return out;
}

function sshArgs(env) {
  const args = ["-T", "-o", "BatchMode=yes", "-o", "ConnectTimeout=10", "-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"];
  // One connection for the whole command: a security key is touched once.
  if (env.XDG_RUNTIME_DIR) args.push("-o", "ControlMaster=auto", "-o", `ControlPath=${env.XDG_RUNTIME_DIR}/capy-delegate-%C`, "-o", "ControlPersist=60");
  return args;
}

/** Marks the lines that another machine wrote, so they cannot pass for messages of this command, and hides the key of capy-web. */
const quoted = (host, text) => (host && text ? text.replace(/token=[\w-]+/g, "token=…").split("\n").map((l, i) => `${i ? "  " : ""}${host}| ${l}`).join("\n") : text);

/** How much a download may take in that folder: half of what is free. */
const room = (dir) => {
  const disk = statfsSync(dir);
  return Math.max(1024 * 1024, (disk.bavail * disk.bsize) / 2);
};

/** Unpacks a downloaded tar. One that is compressed, or holds more than what fits, is refused before writing. */
export function unpack(env, tar, dir) {
  const here = machine(env);
  // Through stdin, because tar opens a compressed file by itself when it gets its name.
  const read = (args) => {
    const stdin = openSync(tar, "r");
    try {
      return here.sh(["tar", ...args, "-f", "-"], { stdin });
    } finally {
      closeSync(stdin);
    }
  };
  const magic = Buffer.alloc(5);
  const fd = openSync(tar, "r");
  try {
    readSync(fd, magic, 0, 5, 257);
  } finally {
    closeSync(fd);
  }
  if (magic.toString("latin1") !== "ustar") fail("the other side sent a file that is not a plain tar; nothing was changed");
  mkdirSync(dir, { mode: 0o700 });
  // An empty file takes space too.
  const bytes = read(["--numeric-owner", "-tv"]).split("\n").reduce((sum, line) => sum + Math.max(4096, Number(line.split(/\s+/)[2]) || 0), 0);
  if (bytes > room(dir)) fail("what the other side sent does not fit on this disk; nothing was changed");
  read(["-C", dir, "-x"]);
}

// Runs a command with its output in the descriptor 3, up to $1 bytes, and prints its exit code. A limit on
// ssh itself would not count: with a shared connection another process writes.
const CAPPED = 'limit=$1; shift; { { "$@"; echo "$?" >&4; } | head -c "$limit" >&3; } 4>&1';

export function machine(env, host = null) {
  const run = (argv, { stdin = "", stdout = "pipe", inherit = false, timeout, maxBytes } = {}) => {
    const command = host ? ["ssh", ...sshArgs(env), "--", host, commandLine(argv)] : argv;
    const [program, ...args] = maxBytes ? ["sh", "-c", CAPPED, "sh", String(maxBytes), ...command] : command;
    const input = typeof stdin === "number" ? {} : { input: stdin };
    const stdio = [typeof stdin === "number" ? stdin : "pipe", inherit ? "inherit" : maxBytes ? "pipe" : stdout, inherit ? "inherit" : "pipe", ...(maxBytes ? [stdout] : [])];
    const result = spawnSync(program, args, { env, stdio, ...input, maxBuffer: MAX_OUTPUT, timeout });
    if (maxBytes && result.status === 0) result.status = Number(result.stdout);
    if (result.error?.code === "ENOENT") fail(`${program} is not installed`);
    if (result.error?.code === "ETIMEDOUT") fail(`no answer in ${timeout / 1000} s from ${host ?? program}`);
    if (host && result.status === SSH_FAILED) fail(`could not connect to ${host}: ${quoted(host, String(result.stderr ?? "").trim()) || "ssh failed"} (key or agent access is needed: passwords are not asked here)`);
    return { code: result.status ?? 1, stdout: String(result.stdout ?? ""), stderr: String(result.stderr ?? "") };
  };
  const checked = (argv, options) => {
    const result = run(argv, options);
    if (result.code !== 0) fail(quoted(host, result.stderr.trim().replace(/^capy-move-to-machine: /gm, "")) || `${argv[0]} failed (${result.code})`);
    return result.stdout;
  };
  const call = (name, args, options) => checked(["sh", "-s", "--", ...args], { stdin: script(name), ...options });

  return {
    host,
    run,
    sh: checked,
    repo: (...args) => parseOutput(call("repo.sh", args)),
    repoText: (...args) => call("repo.sh", args),
    web: (...args) => parseOutput(call("web.sh", args)),
    agent: (...args) => parseOutput(call("agent.sh", args)),

    /** Copies a local file here, whole or not at all, and checks it arrived intact. */
    put(from, to) {
      const fd = openSync(from, "r");
      try {
        checked(["sh", "-c", 'umask 077; mkdir -p "$(dirname "$1")" && cat > "$1.part" && mv "$1.part" "$1"', "sh", to], { stdin: fd });
      } finally {
        closeSync(fd);
      }
      this.verify(from, to);
    },

    /** Downloads a file; `limit` is the most it can take here, whatever the other side says. */
    get(from, to, limit = Infinity) {
      mkdirSync(dirname(to), { recursive: true, mode: 0o700 });
      const fd = openSync(to, "w", 0o600);
      // The other side decides how much it sends: it must not fill this disk.
      const most = Math.floor(Math.min(limit, room(dirname(to))));
      try {
        const { code, stderr } = run(["cat", from], { stdout: fd, maxBytes: most + 1 });
        if (fstatSync(fd).size > most) fail(`${host} sent more than the ${size(most)} that fit here; nothing was changed`);
        if (code !== 0) fail(quoted(host, stderr.trim()) || `could not download ${from}`);
      } finally {
        closeSync(fd);
      }
      this.verify(to, from);
    },

    verify(local, remote) {
      const sum = (text) => text.trim().split(/\s+/)[0];
      const here = sum(String(spawnSync("sha256sum", ["--", local], { env }).stdout));
      if (!here || sum(checked(["sha256sum", "--", remote])) !== here) fail(`${local} did not arrive intact; try again`);
    },
  };
}
