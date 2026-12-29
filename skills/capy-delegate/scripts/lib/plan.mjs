// Pure decisions of a delegation: argument parsing, validation, the plan's text and its hash.

import { createHash } from "node:crypto";
import { posix } from "node:path";

export class DelegateError extends Error {}
export const fail = (message) => { throw new DelegateError(message); };

/** How each agent resumes a conversation and how it names it in the environment of its commands. */
export const AGENTS = {
  claude: { program: "claude", name: "Claude Code", env: "CLAUDE_CODE_SESSION_ID", login: "claude auth login", resume: (id, p) => ["claude", "--resume", id, p], fresh: (p) => ["claude", p] },
  codex: { program: "codex", name: "Codex", env: "CODEX_THREAD_ID", login: "codex login", resume: (id, p) => ["codex", "resume", id, p], fresh: (p) => ["codex", p] },
  opencode: { program: "opencode", name: "opencode", env: "OPENCODE_SESSION_ID", login: "opencode auth login", resume: (id, p) => ["opencode", "--session", id, "--prompt", p], fresh: (p) => ["opencode", "--prompt", p] },
  // Its conversations keep working in the folder they were created in, whatever the current one is.
  agy: { program: "agy", name: "Antigravity CLI", env: "ANTIGRAVITY_CONVERSATION_ID", login: "agy login --no-browser", samePath: true, resume: (id, p) => ["agy", "--conversation", id, "-i", p], fresh: (p) => ["agy", "-i", p] },
};

const SAFE_ID = /^[A-Za-z0-9_][A-Za-z0-9_-]{0,127}$/;
const SAFE_HOST = /^(?:[A-Za-z0-9._][A-Za-z0-9._-]*@)?[A-Za-z0-9._][A-Za-z0-9._-]{0,252}$/;

export const cleanConversation = (id) => (SAFE_ID.test(id) ? id : fail(`invalid conversation id: ${JSON.stringify(id)}`));
export const cleanHost = (host) => (typeof host === "string" && SAFE_HOST.test(host) ? host : fail("invalid host: use an ~/.ssh/config alias, host or user@host"));

/** Quotes one word for any POSIX-like login shell. */
export const quote = (word) => (/^[A-Za-z0-9_@%+=:,./-]+$/.test(word) ? word : `'${word.replaceAll("'", "'\\''")}'`);
export const commandLine = (argv) => argv.map(quote).join(" ");

/** `--flag value`, `--flag=value`, repeated `lists`, `switches`, and everything after `--` in `rest`. */
export function parseArgs(argv, { values = [], lists = [], switches = [] } = {}) {
  const out = { _: [], rest: null, ...Object.fromEntries(lists.map((l) => [l, []])) };
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i];
    if (arg === "--") {
      out.rest = argv.slice(i + 1);
      break;
    }
    if (!arg.startsWith("--")) {
      out._.push(arg);
      continue;
    }
    const eq = arg.indexOf("=");
    const name = arg.slice(2, eq < 0 ? undefined : eq);
    if (switches.includes(name) && eq < 0) {
      out[name] = true;
      continue;
    }
    if (!values.includes(name) && !lists.includes(name)) fail(`unknown option --${name}`);
    const value = eq < 0 ? argv[++i] : arg.slice(eq + 1);
    if (value === undefined || value === "") fail(`--${name} needs a value`);
    if (lists.includes(name)) out[name].push(value);
    else out[name] = value;
  }
  return out;
}

/** A path inside the repository, relative and normalized; never `.git` and never outside. */
export function insidePath(path) {
  const clean = posix.normalize(path).replace(/\/$/, "");
  const parts = clean.split("/");
  if (!clean || clean === "." || posix.isAbsolute(clean) || parts.includes("..") || /[\0\n\r\t]/.test(clean)) fail(`invalid path: ${JSON.stringify(path)} (use a path inside the repository)`);
  if (parts.some((p) => p.toLowerCase() === ".git")) fail(`${path} belongs to git and never travels`);
  return clean;
}

/** Where the project goes when no folder is given: the same place relative to the home folder. */
export function defaultDir(root, home) {
  const base = home.replace(/\/$/, "");
  return root.startsWith(`${base}/`) ? `~/${root.slice(base.length + 1)}` : root;
}

export function checkDir(dir) {
  if (!/^(~\/|\/)/.test(dir) || /[\0\n\r\t"\\]/.test(dir) || dir.split("/").includes("..") || /^(~\/|\/)$/.test(dir)) fail("the destination folder must be absolute or start with ~/");
  return dir.replace(/\/+$/, "");
}

/**
 * The address where a browser reaches the capy-web of the destination: only scheme, host and port.
 * `own` are the names and IP addresses of this machine.
 */
export function cleanWebAddress(text, own = []) {
  const url = URL.canParse(text) ? new URL(text) : null;
  if (!url || !/^https?:$/.test(url.protocol) || !/^([a-z0-9.-]*[a-z0-9-]|\[[0-9a-f:.]+\])$/.test(url.hostname) || url.username || url.password || url.pathname !== "/" || /[?#]/.test(text)) fail("--web-at must be only http(s)://<host>[:<port>], without a path or a key");
  // Its page would share the browser origin, and the stored key, of this machine's own capy-web.
  if (loopback(url.origin) || own.includes(url.hostname.replace(/^\[|\]$/g, ""))) fail("--web-at is for an address other devices can open: for this machine, leave it out and a tunnel is given");
  return url.origin;
}

/** Whether an address only reaches the machine that opens it. */
const loopback = (address) => /^((.*\.)?localhost|\[::(1|ffff:.*)?\]|0\.0\.0\.0|127(\.\d+){3})$/.test(new URL(address).hostname);

/** Whether the key of capy-web would cross a network in clear text: Tailscale encrypts by itself. */
export function clearText(address) {
  const { protocol, hostname } = new URL(address);
  const [a, b] = /^\d+(\.\d+){3}$/.test(hostname) ? hostname.split(".").map(Number) : [];
  return protocol === "http:" && !loopback(address) && !hostname.startsWith("[fd7a:115c:a1e0:") && !(a === 100 && b >= 64 && b < 128) && !hostname.endsWith(".ts.net");
}

/** Claude's folder for a working directory; any other name works too, for paths it would shorten. */
export function claudeProject(dir, id) {
  const name = dir.replace(/[^A-Za-z0-9]/g, "-");
  return name.length <= 200 ? name : `capy-delegate-${id}`;
}

export const conversationPath = (agent, main, dir, id) => (agent === "claude" ? `projects/${claudeProject(dir, id)}/${id}.jsonl` : main);

const parts = (v) => (v ?? "").split(".").map(Number);
/** Negative when `a` is older than `b`; null when either is unknown. */
export function compareVersions(a, b) {
  const [x, y] = [parts(a), parts(b)];
  if (x.length < 3 || y.length < 3 || [...x, ...y].some(Number.isNaN)) return null;
  return x[0] - y[0] || x[1] - y[1] || x[2] - y[2];
}

/**
 * Whether the destination can take the work. `blockers` stop the delegation; `warnings` are shown.
 * `remote` and `local` are the probes of `agent.sh`; `target` the state of the folder.
 */
export function assess({ agent, local, remote, target, dir, root, needBytes, conversation, skipLogin }) {
  const spec = AGENTS[agent];
  const blockers = [];
  const warnings = [];
  if (remote.os !== "Linux") blockers.push(`the destination runs ${remote.os || "an unknown system"}; only Linux is supported`);
  for (const tool of remote.missingTools) blockers.push(`${tool} is not installed on the destination`);
  if (!remote.agent) {
    blockers.push(`${spec.name} (${spec.program}) is not installed on the destination: install it there first`);
  } else {
    if (!remote.signed_in) (skipLogin ? warnings : blockers).push(`${spec.name} is not signed in on the destination: run there "${spec.login}"`);
    const order = compareVersions(remote.agent_version, local.agent_version);
    if (order === null) warnings.push(`could not compare the versions of ${spec.name}`);
    else if (order < 0) blockers.push(`${spec.name} is older on the destination (${remote.agent_version}) than here (${local.agent_version}): update it`);
    else if (order !== 0) warnings.push(`${spec.name} is ${remote.agent_version} on the destination and ${local.agent_version} here`);
  }
  if (target.startsWith("blocked:")) blockers.push(`the folder ${dir} cannot be used: ${target.slice(8)}`);
  else if (target === "clone") warnings.push(`${dir} is an existing clone: its files and branches will match this one, and what they replace is kept in refs/capy-delegate/backup`);
  else if (target === "ours") warnings.push(`${dir} holds an earlier delegation: anything different there is kept in refs/capy-delegate/backup`);
  if (remote.writable === false) blockers.push(`no permission to write ${dir}`);
  if (remote.free_kb === null) warnings.push("could not tell the free space on the destination");
  else if (remote.free_kb * 1024 < needBytes * 2) blockers.push(`not enough free space: ${size(remote.free_kb * 1024)} free, about ${size(needBytes * 2)} needed`);
  if (spec.samePath && conversation && dir !== root) blockers.push(`${spec.name} keeps working in the folder where the conversation started (${root}): use --dir ${quote(root)} (a symbolic link is fine) or --note-only`);
  if (remote.arch !== local.arch) warnings.push(`the destination is ${remote.arch} and this machine ${local.arch}: compiled files must be rebuilt`);
  if (!remote.capyd) warnings.push("capyd is not on the destination: capy installs it when you connect the SSH Space");
  else if (local.capyd && remote.capyd !== local.capyd) warnings.push("capyd speaks another protocol version there: capy will ask before replacing it");
  if (remote.kills_on_logout) warnings.push("the destination ends your processes when you log out (KillUserProcesses=yes): the agent would stop with the connection");
  if (remote.no_linger && !remote.kills_on_logout) warnings.push("the destination deletes your runtime folder when you log out, and capy would lose sight of its terminals there: run once on it: loginctl enable-linger");
  return { blockers, warnings };
}

export function size(bytes) {
  const units = ["B", "KB", "MB", "GB", "TB"];
  let n = bytes;
  let u = 0;
  while (n >= 1024 && u < units.length - 1) [n, u] = [n / 1024, u + 1];
  return `${n >= 10 || u === 0 ? Math.round(n) : n.toFixed(1)} ${units[u]}`;
}

/** The agents' own sign-in files, which never travel, not even when approved. */
export const agentCredentials = (path) => /(^|\/)(\.credentials\.json|oauth_creds\.json|\.claude\.json|\.?(codex|opencode)[^/]*\/auth\.json)$/i.test(path);

/** Untracked files that git would send and that look like secrets. */
export const looksSecret = (path) => /(^|\/)(\.envrc|\.env(\.(?!example|sample|template)[^/]*)?|\.netrc|\.npmrc|\.pypirc|id_(rsa|ed25519|ecdsa)|\.?credentials(\.json)?|auth\.json|[^/]*\.(pem|key|p12|pfx|keystore))$/i.test(path);

export const planHash = (plan) => createHash("sha256").update(JSON.stringify(plan)).digest("hex");

/** Text for the terminal without control or direction characters, which could forge what the user reads. */
export const safeText = (text) => String(text).replace(/[\x00-\x09\x0b-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, "?");
/** The same for one value inside a line: it cannot start a line of its own. */
export const printable = (text) => safeText(String(text).replaceAll("\n", "\\n"));
const count = (n, one, many = `${one}s`) => `${n} ${n === 1 ? one : many}`;

export function renderPlan(plan) {
  const row = (label, lines) => (Array.isArray(lines) ? lines : [lines]).map((l, i) => `${(i ? "" : label).padEnd(12)}${printable(l)}`);
  const s = plan.summary;
  return [
    ...row("Destination", `${plan.host}:${plan.dir}`),
    ...row("Agent", `${AGENTS[plan.agent].name}, installed${plan.signedIn ? " and signed in" : " (sign-in NOT verified)"}`),
    ...row("Task", plan.task.split("\n")),
    ...row("Send", [
      `${count(s.branches, "branch", "branches")}, ${count(s.stashes, "stash", "stashes")}, ${count(s.changed, "changed file")}, ${count(s.untracked, "new file")} (about ${size(s.bytes)})`,
      plan.conversation ? `the conversation ${plan.conversation} (${size(plan.conversationBytes)}), once the agent is closed` : "no conversation: a new one starts from the note",
      ...plan.include.map((p) => `${p} (ignored by git; may hold secrets)`),
      ...s.secrets.slice(0, 40).map((p) => `${p} (NOT ignored by git and looks like a secret)`),
      ...s.stashed.slice(0, 40).map((p) => `${p} (ignored by git, or looks like a secret)`),
      ...(s.stashed.length > 40 ? [`${s.stashed.length - 40} MORE such files in stashes`] : []),
      ...(s.secrets.length > 40 ? [`${s.secrets.length - 40} MORE files that look like secrets`] : []),
    ]),
    ...(plan.setup.length ? row("Set up", plan.setup) : []),
    ...row("Verify", plan.verify.length ? plan.verify : "nothing: no --verify command was given"),
    ...(plan.web?.running ? row("capy-web", ["uses the one already running there, and adds the project to it; nothing is installed or stopped"]) : []),
    ...(plan.web && !plan.web.running ? row("capy-web", [`copies capy-web, capyd and the interface (${size(plan.web.bytes)}) from ${plan.web.bin} to ~/.local/share/capy-delegate there`, "and leaves it running with a key, listening only on that machine, until the work comes back"]) : []),
    ...(plan.web ? row("Open it", plan.web.at ? `at ${plan.web.at}, also with this machine off` : "through this machine, with an SSH tunnel: with it off, only --web-at gives an address") : []),
    ...(plan.allowRun ? row("Commands", "the agent may run ANY other command in that folder as your user") : []),
    ...row("Stays here", ["credentials, caches, dependencies, Docker images and volumes", ...s.staysHere]),
    ...(plan.warnings.length ? row("Warnings", plan.warnings) : []),
  ].join("\n");
}

export const NOTE_PROMPT = (path) => `This work moved to another machine. Read ${path}, check the state of the repository and continue.`;
export const BACK_PROMPT = (path) => `This work is back on the original machine. Read ${path}, check the state of the repository and continue.`;
