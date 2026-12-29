#!/usr/bin/env node
// Moves the work of a coding agent to an SSH host and back: the git state, the agent's own
// conversation and a hand-off note. See ../SKILL.md. Nothing is sent before the user approves the
// plan, nothing is overwritten without a copy, and this machine keeps its work until `back`.

import { spawnSync } from "node:child_process";
import { createHash, randomBytes } from "node:crypto";
import { chmodSync, closeSync, copyFileSync, existsSync, lstatSync, mkdirSync, openSync, readdirSync, readFileSync, readSync, realpathSync, renameSync, rmSync, statSync, writeFileSync } from "node:fs";
import { homedir, hostname, networkInterfaces } from "node:os";
import { basename, dirname, join, resolve } from "node:path";
import { agentCredentials, AGENTS, assess, checkDir, cleanConversation, cleanHost, cleanWebAddress, clearText, BACK_PROMPT, commandLine, conversationPath, defaultDir, DelegateError, fail, insidePath, looksSecret, NOTE_PROMPT, parseArgs, planHash, printable, quote, renderPlan, safeText, size } from "./lib/plan.mjs";
import { machine, unpack } from "./lib/remote.mjs";
import { describeBundle, findBundle, freePort, packArgs, spaceFile, spaceId } from "./lib/web.mjs";

const MAX_NOTE = 256 * 1024;
/** The ports that `web.sh` tries for a capy-web of its own. */
const [WEB_PORT, LAST_WEB_PORT] = [7474, 7493];
const MAX_LISTED = 40;
const REMOTE_STATE = ".local/state/capy/delegate";
const CACHES = /^(node_modules|target|dist|build|out|\.venv|venv|__pycache__|\.next|\.turbo|\.cache|\.gradle|\.pytest_cache|\.mypy_cache|coverage)$/;
const LOCKFILES = [["pnpm-lock.yaml", "pnpm install --frozen-lockfile"], ["package-lock.json", "npm ci"], ["yarn.lock", "yarn install --immutable"], ["bun.lock", "bun install --frozen-lockfile"], ["Cargo.lock", "cargo fetch --locked"], ["uv.lock", "uv sync --frozen"], ["poetry.lock", "poetry install"], ["go.sum", "go mod download"], ["Gemfile.lock", "bundle install"], ["composer.lock", "composer install"]];
const COMPOSE = ["compose.yaml", "compose.yml", "docker-compose.yaml", "docker-compose.yml"];

const USAGE = `usage: capy-delegate <command>

  check <host> [--dir <folder>] [--agent <name>] [--conversation <id>]
        look at this project and the destination; writes nothing on either side
  plan <host> --task <text> [options]
        validate the destination and save the plan the user has to approve
          --dir <folder>         destination (default: same path relative to the home folder)
          --agent <name>         ${Object.keys(AGENTS).join(" | ")} (default: detected)
          --conversation <id>    default: the one this command runs in
          --note-only            start a new conversation there from the note
          --include <path>       also send a file git ignores (repeat)
          --setup <command>      prepare the destination (repeat)
          --verify <command>     prove it works there (repeat)
          --web                  leave capy-web running there, to go on from a browser
          --web-from <folder>    the capy-web to send (default: the one already running
                                 there, or else the one installed here)
          --web-at <address>     where a browser reaches the capy-web of the destination
                                 without this machine, such as http://<tailscale ip>:7474
          --allow-run            also allow commands that are not in the plan
          --skip-login-check     continue although the agent does not look signed in
  approve [id] [--confirmed <code>]
                                 accept the plan the user has read
  send                           copy the git state; repeat it after more changes
  run [-- <command>]             install capy-web if planned, run --setup and --verify; or one command
  handoff --note <file> [--unverified]
                                 leave the note; prints what the user runs to finish
  handoff --finish [--agent-closed]
                                 with the agent closed: send the last changes and the conversation
  back [--include <path>] [--skip-conversation] [--agent-closed] [--agent-closed-there]
       [--confirmed <code>]      show what would come back; with the user's yes, bring it
  web [--stop | --web-at <address>]
                                 open the capy-web of the destination, or stop it
  status                         where the work is and what changed

Options for all: --json (check, plan, status)
Without a terminal, approve and back give the code that --confirmed takes: ask the user first`;

// ---------------------------------------------------------------- state on this machine

function stateDir(env) {
  return join(env.XDG_STATE_HOME || join(env.HOME || homedir(), ".local/state"), "capy/delegate");
}

function save(ctx, state) {
  const dir = join(stateDir(ctx.env), state.id);
  mkdirSync(dir, { recursive: true, mode: 0o700 });
  const file = join(dir, "state.json");
  writeFileSync(`${file}.part`, JSON.stringify(state, null, 2), { mode: 0o600 });
  renameSync(`${file}.part`, file);
}

function allStates(env) {
  let ids = [];
  try {
    ids = readdirSync(stateDir(env));
  } catch {
    return [];
  }
  return ids.flatMap((id) => {
    try {
      return [JSON.parse(readFileSync(join(stateDir(env), id, "state.json"), "utf8"))];
    } catch {
      return [];
    }
  }).sort((a, b) => b.created - a.created);
}

function repoRoot(ctx) {
  const out = spawnSync("git", ["rev-parse", "--show-toplevel"], { cwd: ctx.cwd, env: ctx.env, encoding: "utf8" });
  if (out.status !== 0) fail("this folder is not a git repository: only git projects can be delegated");
  return realpathSync(out.stdout.replace(/\n$/, ""));
}

const CLOSED = ["returned", "superseded"];

const agentEnv = (env) => Object.fromEntries(["CLAUDE_CONFIG_DIR", "CODEX_HOME"].filter((k) => env[k]).map((k) => [k, env[k]]));

/** The delegation of this repository that is not finished, or the one named by `id`. */
function current(ctx, id = null) {
  const root = repoRoot(ctx);
  const found = allStates(ctx.env).find((s) => s.root === root && (id ? s.id === id : !CLOSED.includes(s.phase)));
  if (!found) fail(id ? `there is no delegation ${id} for ${root}` : `there is no delegation in progress for ${root}; start with: capy-delegate plan <host>`);
  // The user finishes in another terminal, which may not have the agent's own folder settings.
  ctx.env = { ...ctx.env, ...found.agentEnv };
  return found;
}

/**
 * Runs `work` while no other command touches the same delegation. It gets the state as it is once
 * the lock is held: another command may have changed it since `state` was read.
 */
function locked(ctx, state, phases, work) {
  const file = join(stateDir(ctx.env), state.id, "lock");
  const mine = () => writeFileSync(file, String(process.pid), { flag: "wx", mode: 0o600 });
  try {
    mine();
  } catch {
    const pid = Number(readFileSync(file, "utf8"));
    if (pid && existsSync(`/proc/${pid}`)) fail(`another command of this delegation is running (pid ${pid})`);
    rmSync(file, { force: true });
    mine();
  }
  try {
    const fresh = JSON.parse(readFileSync(join(stateDir(ctx.env), state.id, "state.json"), "utf8"));
    if (phases) requireApproved(fresh, phases);
    return work(fresh);
  } finally {
    rmSync(file, { force: true });
  }
}

function requireApproved(state, phases) {
  if (!state.approved || state.approved !== planHash(state.plan)) fail("the user has not approved this plan: ask them, and then use: capy-delegate approve");
  if (!phases.includes(state.phase)) fail(state.phase === "remote" ? "the work is on the destination; bring it back first with: capy-delegate back" : `not possible while the delegation is "${state.phase}"`);
}

const remoteDir = (state) => `${state.remoteHome}/${REMOTE_STATE}/${state.id}`;
const stamp = (ctx) => new Date(ctx.now()).toISOString().replace(/\D/g, "").slice(0, 14);
const knownSums = (ctx, conversation) => allStates(ctx.env).filter((s) => s.plan.conversation === conversation).flatMap((s) => s.sums ?? []).join(" ") || "-";

// ---------------------------------------------------------------- looking at both sides

function gitLines(root, env, args) {
  const out = spawnSync("git", ["-C", root, ...args], { env: { ...env, GIT_OPTIONAL_LOCKS: "0" }, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  if (out.status !== 0) fail(`git ${args[0]}: ${out.stderr.trim()}`);
  return out.stdout.split(args.includes("-z") ? "\0" : "\n").filter(Boolean);
}

const fileSize = (path) => lstatSync(path, { throwIfNoEntry: false })?.size ?? 0;

/** The first items of a list, saying how many are left out. */
const some = (items, show) => [...items.slice(0, MAX_LISTED).map(show), ...(items.length > MAX_LISTED ? [`  and ${items.length - MAX_LISTED} more`] : [])];

const newFiles = (ctx, root) => gitLines(root, ctx.env, ["ls-files", "-o", "--exclude-standard", "-z"]);

/** Files with content that is not in any commit yet and that look like secrets: new, staged or edited. */
function exposedSecrets(ctx, root) {
  const edited = [[], ["--cached"]].flatMap((flag) => gitLines(root, ctx.env, ["diff", ...flag, "--name-only", "--no-renames", "--diff-filter=ACMT", "-z", "HEAD"]));
  return [...new Set([...newFiles(ctx, root), ...edited])].filter((f) => !f.endsWith("/") && looksSecret(f));
}

/** Files kept only in a stash made with --all, or that look like secrets there. */
function stashedSecrets(ctx, root) {
  return gitLines(root, ctx.env, ["stash", "list", "--format=%H %P"]).flatMap((line) => {
    const [stash, , , untracked] = line.split(" ");
    if (!untracked) return [];
    const files = gitLines(root, ctx.env, ["ls-tree", "-r", "--name-only", "-z", untracked]);
    const ignored = spawnSync("git", ["-C", root, "check-ignore", "--no-index", "--stdin", "-z"], { env: ctx.env, encoding: "utf8", input: files.join("\0") }).stdout.split("\0");
    return files.filter((f) => ignored.includes(f) || looksSecret(f)).map((f) => `${f} in the stash ${stash.slice(0, 10)}`);
  });
}

/** Stops if the agents' own sign-in files would travel with the repository. */
const credentialFiles = (ctx, root) => [...newFiles(ctx, root), ...gitLines(root, ctx.env, ["ls-files", "-z"])].filter(agentCredentials);

function inspectProject(ctx, root) {
  const git = (...args) => gitLines(root, ctx.env, args);
  const untracked = newFiles(ctx, root);
  const files = untracked.filter((p) => !p.endsWith("/"));
  const changed = git("diff", "--name-only", "-z", "HEAD");
  const packed = Object.fromEntries(git("count-objects", "-v").map((l) => l.split(": ")));
  const sizes = files.map((p) => [p, fileSize(join(root, p))]);
  return {
    branches: git("for-each-ref", "--format=%(refname)", "refs/heads").length,
    stashes: git("stash", "list", "--format=%H").length,
    changed: changed.length,
    untracked: files.length,
    bytes: (Number(packed.size) + Number(packed["size-pack"])) * 1024 + sizes.reduce((n, [, s]) => n + s, 0),
    big: sizes.filter(([, s]) => s > 50 * 1024 * 1024).map(([p, s]) => `${p} (${size(s)})`).slice(0, MAX_LISTED),
    secrets: exposedSecrets(ctx, root),
    stashed: stashedSecrets(ctx, root),
    hidden: git("ls-files", "-v", "-z").filter((l) => /^[a-zS] /.test(l)).map((l) => l.slice(2)).slice(0, MAX_LISTED),
    credentials: credentialFiles(ctx, root),
    nested: untracked.filter((p) => p.endsWith("/")).slice(0, MAX_LISTED),
    ignored: git("ls-files", "-o", "-i", "--exclude-standard", "--directory", "-z").filter((p) => !CACHES.test(basename(p))).slice(0, MAX_LISTED),
    submodules: existsSync(join(root, ".gitmodules")),
    lfs: existsSync(join(root, ".gitattributes")) && readFileSync(join(root, ".gitattributes"), "utf8").includes("filter=lfs"),
    setup: LOCKFILES.filter(([f]) => existsSync(join(root, f))).map(([, c]) => c),
    compose: COMPOSE.find((f) => existsSync(join(root, f))) ?? null,
  };
}

function detectAgent(ctx, wanted) {
  if (wanted) return AGENTS[wanted] ? wanted : fail(`unknown agent ${wanted}: use ${Object.keys(AGENTS).join(", ")}`);
  const found = Object.keys(AGENTS).filter((a) => ctx.env[AGENTS[a].env]);
  return found.length === 1 ? found[0] : fail("could not tell which agent this is: use --agent and --conversation");
}

function probe(on, agent, dir, login = "-") {
  const out = on.agent("probe", agent, dir, login);
  return { ...out, missingTools: out.list("missing"), signed_in: out.signed_in === "yes", kills_on_logout: out.kills_on_logout === "yes", no_linger: out.no_linger === "yes", flock: out.flock === "yes", free_kb: /^\d+$/.test(out.free_kb ?? "") ? Number(out.free_kb) : null, writable: out.writable !== "no" };
}

function survey(ctx, host, options) {
  const root = repoRoot(ctx);
  const agent = detectAgent(ctx, options.agent);
  const here = machine(ctx.env);
  const there = machine(ctx.env, cleanHost(host));
  const dir = checkDir(options.dir ?? defaultDir(root, ctx.env.HOME || homedir()));

  const remote = probe(there, agent, dir, "login");
  const local = probe(here, agent, root);
  const conversation = options["note-only"] ? null : cleanConversation(options.conversation ?? ctx.env[AGENTS[agent].env] ?? fail("could not tell which conversation this is: use --conversation <id> or --note-only"));
  const found = conversation ? here.agent("locate", agent, conversation, root) : null;
  if (conversation && !found.main) fail(`the conversation ${conversation} of ${AGENTS[agent].name} was not found on this machine: check the id or use --note-only`);

  const project = inspectProject(ctx, root);
  const key = createHash("sha256").update(`${hostname()}\0${root}`).digest("hex").slice(0, 32);
  const rootCommit = gitLines(root, ctx.env, ["rev-list", "--max-parents=0", "HEAD"])[0];
  const target = remote.missingTools.includes("git") ? { dir, target: "absent" } : there.repo("target", dir, key, rootCommit);
  const conversationBytes = Number(found?.size ?? 0);
  const wantsWeb = Boolean(options.web || options["web-from"] || options["web-at"]);
  const running = wantsWeb && !options["web-from"] ? there.web("running") : null;
  const inUse = running?.running === "yes";
  const { blockers, warnings } = assess({ agent, local, remote, target: target.target, dir: target.dir, root, needBytes: project.bytes + conversationBytes + (wantsWeb && !inUse ? 100 * 1024 * 1024 : 0), conversation, skipLogin: options["skip-login-check"] });
  for (const file of project.credentials) blockers.push(`${file} holds an agent's credentials and would travel with the repository: move it out or make git ignore it`);
  for (const file of project.hidden) warnings.push(`${file} is marked skip-worktree or assume-unchanged: its local edits travel and show as normal changes there`);
  if (project.compose) warnings.push(`Docker images and volumes of ${project.compose} stay here: whatever data the task needs must be recreated there`);
  if (project.submodules) warnings.push("submodules do not travel: run git submodule update --init there; their unpushed commits stay here");
  if (project.lfs) warnings.push("Git LFS files travel as pointers: run git lfs pull there");
  for (const path of project.nested) warnings.push(`${path} is another repository and stays here`);
  for (const file of project.big) warnings.push(`large file: ${file}`);
  const web = wantsWeb ? chooseWeb(ctx, options, inUse, running?.key === "known") : null;
  if (web?.running && !web.keyKnown) warnings.push("the key of the capy-web running there is not known: you will need the one you already use to open it");
  if (web?.running && web.at && !ctx.answers(web.at)) warnings.push(`no capy-web answers at ${web.at} now: without that address, an SSH tunnel through this machine is given`);
  if (web?.at && clearText(web.at)) warnings.push(`${web.at} is not encrypted: anyone on that network could read the key of your terminals there; prefer Tailscale or https`);
  if (web?.arch && web.arch !== remote.arch) blockers.push(`this capy-web is for ${web.arch} and the destination is ${remote.arch}: use --web-from with the release capy-web-<version>-linux-${remote.arch}.tar.gz, unpacked`);
  if (web && !remote.flock) blockers.push("flock is not installed on the destination: capy-web needs it to add the Space");
  return { web, root, agent, host, dir: target.dir, key, rootCommit, conversation, conversationBytes, remote, local, target: target.target, project, blockers, warnings };
}

/** The capy-web of the plan: the one already running there, or a copy to send; `at` is its address from outside. */
function chooseWeb(ctx, options, running, keyKnown) {
  const at = options["web-at"] ? cleanWebAddress(options["web-at"], ownAddresses()) : null;
  if (running) return { running, keyKnown, at };
  return { ...describeBundle(findBundle(ctx.env, options["web-from"] ? resolve(ctx.cwd, options["web-from"]) : null)), at };
}

/** The names and IP addresses of this machine. */
const ownAddresses = () => [hostname().toLowerCase(), ...Object.values(networkInterfaces()).flat().map((i) => i.address)];

/**
 * Whether a capy-web answers at that address, asked from this machine and without its key. Not if
 * the name leads back to this machine, nor if it only serves another address (421).
 */
export function webAnswers(at, env, own = ownAddresses(), loopback = "^(::ffff:)?(127\\.|0\\.0\\.0\\.0$)|^::1?$") {
  const ask = 'const [at, own, loopback] = process.argv.slice(1); const host = new URL(at).hostname.replace(/^\\[|\\]$/g, ""); require("dns").promises.lookup(host, { all: true }).then((found) => (found.some((f) => JSON.parse(own).includes(f.address) || new RegExp(loopback).test(f.address)) ? null : fetch(at, { method: "HEAD", redirect: "manual", signal: AbortSignal.timeout(5000) }))).then((r) => process.exit(r?.headers.get("x-capy-web") === "1" && r.status !== 421 ? 0 : 1), () => process.exit(1))';
  return spawnSync(process.execPath, ["-e", ask, at, JSON.stringify(own), loopback], { env, stdio: "ignore", timeout: 8000 }).status === 0;
}

// ---------------------------------------------------------------- commands

function check(ctx, argv) {
  const options = parseArgs(argv, { values: ["dir", "agent", "conversation", "web-from", "web-at"], switches: ["json", "note-only", "skip-login-check", "web"] });
  const s = survey(ctx, options._[0], options);
  if (options.json) {
    ctx.out(JSON.stringify(s, null, 2));
  } else {
    const p = s.project;
    const list = (title, items) => (items.length ? [`${title}:`, ...some(items, (i) => `  ${printable(i)}`)] : []);
    ctx.out([
      `${AGENTS[s.agent].name} -> ${s.host}:${s.dir}`,
      `Git: ${p.branches} branches, ${p.stashes} stashes, ${p.changed} changed and ${p.untracked} new files, about ${size(p.bytes)}`,
      s.conversation ? `Conversation: ${s.conversation} (${size(s.conversationBytes)})` : "Conversation: none, a new one starts from the note",
      ...list("Ignored by git, sent only with --include", p.ignored),
      ...list("Not ignored by git, but look like secrets", p.secrets),
      ...list("Likely setup commands", p.setup),
      ...list("Inside stashes: ignored by git, or look like secrets", p.stashed),
      ...list("Warnings", s.warnings),
      ...list("CANNOT CONTINUE", s.blockers),
    ].join("\n"));
  }
  return s.blockers.length ? 3 : 0;
}

/** The regular files behind the approved ignored paths, relative to `root`. */
function includedFiles(root, paths) {
  const walk = (path) => {
    const info = lstatSync(join(root, path), { throwIfNoEntry: false }) ?? fail(`${path} does not exist`);
    if (info.isSymbolicLink()) fail(`${path} is a symbolic link; include the real file`);
    if (info.isDirectory()) return readdirSync(join(root, path)).flatMap((name) => walk(insidePath(`${path}/${name}`)));
    if (agentCredentials(path)) fail(`${path} holds an agent's credentials and never travels: sign in on the other machine`);
    return info.isFile() ? [path] : fail(`${path} is not a regular file`);
  };
  return paths.flatMap((p) => {
    const real = realpathSync(dirname(join(root, p)));
    if (real !== dirname(join(root, p))) fail(`${p} is inside a symbolic link; include the real file`);
    return walk(p);
  });
}

function plan(ctx, argv) {
  const options = parseArgs(argv, { values: ["dir", "agent", "conversation", "task", "web-from", "web-at"], lists: ["include", "setup", "verify"], switches: ["json", "note-only", "skip-login-check", "allow-run", "web"] });
  const task = options.task?.trim() || fail("describe the task with --task: what is done and what is left");
  const root = repoRoot(ctx);
  const open = allStates(ctx.env).filter((s) => s.root === root && !CLOSED.includes(s.phase));
  if (open.some((s) => s.phase === "remote")) fail("the work is already on another machine; bring it back first with: capy-delegate back");
  const include = options.include.map(insidePath);
  includedFiles(root, include);
  for (const path of include) {
    if (spawnSync("git", ["-C", root, "check-ignore", "-q", "--", path], { env: ctx.env }).status !== 0) fail(`${path} is not ignored by git: it travels with the repository already`);
  }

  const s = survey(ctx, options._[0], options);
  if (s.blockers.length) {
    ctx.err(["The work cannot be delegated:", ...s.blockers.map((b) => `  - ${b}`)].join("\n"));
    return 3;
  }
  const state = {
    id: randomBytes(5).toString("hex"),
    created: ctx.now(),
    phase: "planned",
    root,
    key: s.key,
    rootCommit: s.rootCommit,
    remoteHome: s.remote.home,
    agentEnv: agentEnv(ctx.env),
    sums: [],
    plan: {
      host: s.host,
      dir: s.dir,
      agent: s.agent,
      signedIn: s.remote.signed_in,
      conversation: s.conversation,
      conversationBytes: s.conversationBytes,
      task,
      include,
      setup: options.setup,
      verify: options.verify,
      allowRun: Boolean(options["allow-run"]),
      web: s.web,
      warnings: s.warnings,
      summary: { branches: s.project.branches, stashes: s.project.stashes, changed: s.project.changed, untracked: s.project.untracked, bytes: s.project.bytes, secrets: s.project.secrets, stashed: s.project.stashed, staysHere: s.project.ignored.filter((p) => !include.includes(p.replace(/\/$/, ""))).slice(0, 12) },
    },
  };
  for (const old of open) locked(ctx, old, null, (fresh) => (fresh.phase === "remote" ? fail("the work is already on another machine; bring it back first with: capy-delegate back") : save(ctx, { ...fresh, phase: "superseded" })));
  save(ctx, state);
  ctx.out(options.json ? JSON.stringify({ id: state.id, plan: state.plan }, null, 2) : `${renderPlan(state.plan)}\n\nShow this to the user and ask whether they approve it. Only after they say yes, run in ${root}:\n  ${ctx.self} approve ${state.id} --confirmed ${confirmationCode(approvalSubject(state))}`);
  return 0;
}

const confirmationCode = (subject) => createHash("sha256").update(subject).digest("hex").slice(0, 20);

/** Two plans can read the same, for example with a file edited in between: the id tells them apart. */
const approvalSubject = (state) => `${state.id} ${planHash(state.plan)}`;

/**
 * The user's yes: typed in a terminal, or given in the conversation and passed on by the agent. The
 * code comes from `subject`, so an old yes does not serve for something the user has not seen.
 */
function confirm(ctx, question, expected, subject, confirmed) {
  const code = confirmationCode(subject);
  if (confirmed.includes(code)) return;
  if (confirmed.length && !ctx.ask) ctx.err("What the user confirmed is not what would be done now.");
  if (!ctx.ask) fail(`${question.trim() ? `${question.trim()}\n` : ""}nothing was done: ask the user, and only after they say yes repeat the command adding --confirmed ${code}`);
  if (ctx.ask(`${question}\nType ${expected} to accept: `).trim() !== expected) fail("not accepted; nothing was done");
}

function approve(ctx, argv) {
  const options = parseArgs(argv, { lists: ["confirmed"] });
  const state = current(ctx, options._[0]);
  if (state.phase !== "planned") fail(`this plan is already "${state.phase}"`);
  ctx.out(renderPlan(state.plan));
  confirm(ctx, "\nThis copies the project to that machine and lets the agent prepare it there.", state.plan.host, approvalSubject(state), options.confirmed);
  save(ctx, { ...state, phase: "approved", approved: planHash(state.plan) });
  ctx.out(`Approved. Next: ${ctx.self} send`);
  return 0;
}

/** Identifies the content of the approved ignored files, so later edits are noticed. */
function includeHash(root, paths) {
  const hash = createHash("sha256");
  for (const file of includedFiles(root, paths)) hash.update(`${file}\0`).update(createHash("sha256").update(readFileSync(join(root, file))).digest());
  return hash.digest("hex");
}

function sendIncluded(ctx, state, from, to, work, paths, backup) {
  if (!paths.length) return;
  const files = includedFiles(from.root, paths);
  const list = join(work, "include.list");
  writeFileSync(list, files.map((f) => `./${f}\0`).join(""), { mode: 0o600 });
  const tar = join(work, "include.tar");
  machine(ctx.env).sh(["tar", "-C", from.root, "--null", "--no-recursion", "-T", list, "-cf", tar]);
  const dir = remoteDir(state);
  to.put(tar, `${dir}/include.tar`);
  to.sh(["sh", "-c", 'umask 077; rm -rf "$1/include" && mkdir "$1/include" && tar -C "$1/include" -xf "$1/include.tar" && rm "$1/include.tar"', "sh", dir]);
  to.repo("place", state.plan.dir, `${dir}/include`, `${dir}/${backup}`);
}

/** Copies the git state to the destination and checks both sides are identical. */
function transfer(ctx, state) {
  const here = machine(ctx.env);
  const there = machine(ctx.env, state.plan.host);
  const work = join(stateDir(ctx.env), state.id, "out");
  const dir = remoteDir(state);
  const mark = stamp(ctx);
  const { secrets, stashed } = state.plan.summary;
  const added = [...exposedSecrets(ctx, state.root).filter((f) => !secrets.includes(f)), ...stashedSecrets(ctx, state.root).filter((f) => !stashed.includes(f))];
  if (added.length) fail(`these new files look like secrets and are not in the approved plan: ${added.slice(0, 10).map(printable).join(", ")}; make git ignore them, or make a new plan that shows them`);
  const credentials = credentialFiles(ctx, state.root);
  if (credentials.length) fail(`${printable(credentials[0])} holds an agent's credentials and never travels`);
  rmSync(work, { recursive: true, force: true });
  mkdirSync(work, { recursive: true, mode: 0o700 });
  try {
    const included = includeHash(state.root, state.plan.include);
    const { target } = there.repo("target", state.plan.dir, state.key, state.rootCommit, state.id);
    if (target.startsWith("blocked:")) fail(`the folder ${state.plan.dir} cannot be used: ${target.slice(8)}`);
    const tips = join(work, "tips");
    writeFileSync(tips, ["ours", "clone"].includes(target) ? there.repoText("tips", state.plan.dir) : "", { mode: 0o600 });
    const snap = join(work, "snap");
    const sent = here.repo("snapshot", state.root, snap, tips);
    here.repoText("config", state.root, join(work, "config"));
    for (const name of ["bundle", "manifest", "refs", "stashes"]) there.put(join(snap, name), `${dir}/in/${name}`);
    there.put(join(work, "config"), `${dir}/in/config`);
    there.repo("prepare", state.plan.dir, state.key, state.rootCommit, state.id, sent.format, `${dir}/in/config`);
    const got = there.repo("restore", state.plan.dir, `${dir}/in`, mark, target === "ours" ? "own" : "");
    for (const key of ["head_ref", "head_oid", "index_tree", "work_tree"]) if (got[key] !== sent[key]) fail(`the copy does not match this project (${key}); git filters or attributes may differ on the destination`);
    // Not again when nothing changed here: the agent may have adapted its copy to that machine.
    if (target !== "ours" || included !== state.included) sendIncluded(ctx, state, { root: state.root }, there, work, state.plan.include, `backup-${mark}`);
    there.sh(["rm", "-rf", `${dir}/in`, `${dir}/include`]);
    return { sent: { head_ref: sent.head_ref, head_oid: sent.head_oid, index_tree: sent.index_tree, work_tree: sent.work_tree }, refs: readFileSync(join(snap, "refs"), "utf8"), included, backup: got.backup ?? null };
  } finally {
    rmSync(work, { recursive: true, force: true });
  }
}

function send(ctx) {
  return locked(ctx, current(ctx), ["approved", "sent", "ready"], (state) => {
    const { sent, refs, included, backup } = transfer(ctx, state);
    save(ctx, { ...state, phase: "sent", sent, refs, included, verified: false });
    ctx.out(`Sent to ${state.plan.host}:${state.plan.dir} and checked: both sides are identical.${backup ? `\nWhat was there is kept in ${backup}` : ""}`);
    return 0;
  });
}

function remoteRun(state, there, command) {
  const line = `cd ${quote(state.plan.dir)} && ${command}`;
  return there.run(["sh", "-c", 'exec "${SHELL:-/bin/sh}" -lc "$1"', "sh", line], { inherit: true }).code;
}

function run(ctx, argv) {
  const { rest } = parseArgs(argv);
  return locked(ctx, current(ctx), ["sent", "ready"], (state) => runCommands(ctx, state, rest));
}

function runCommands(ctx, state, rest) {
  const there = machine(ctx.env, state.plan.host);
  if (rest?.length) {
    if (!state.plan.allowRun) fail("the approved plan does not allow other commands: make a new plan with --allow-run, or with that command in --setup");
    return remoteRun(state, there, rest.length === 1 ? rest[0] : commandLine(rest));
  }
  installWeb(ctx, state, there);
  for (const command of [...state.plan.setup, ...state.plan.verify]) {
    ctx.err(`$ ${command}`);
    const code = remoteRun(state, there, command);
    if (code !== 0) {
      save(ctx, { ...state, verified: false });
      ctx.err(`failed (${code}): ${command}`);
      return code;
    }
  }
  save(ctx, { ...state, verified: true });
  ctx.out(state.plan.verify.length ? "The destination is ready and verified." : "The destination is ready. The plan had nothing to verify.");
  return 0;
}

/** Sends capy-web once per content, into a folder of its own there. */
function installWeb(ctx, state, there) {
  const { web } = state.plan;
  if (!web || web.running || there.web("has", web.hash).has === "yes") return;
  if (!existsSync(join(web.bin, "capy-web")) || !existsSync(join(web.bin, "capyd")) || !existsSync(web.dist)) fail(`the approved capy-web is no longer in ${web.bin}: put it back, or make a new plan`);
  if (describeBundle(web).hash !== web.hash) fail("the capy-web of this machine changed since the plan was approved: make a new plan");
  const tar = join(stateDir(ctx.env), state.id, "capy-web.tar.gz");
  try {
    machine(ctx.env).sh(packArgs(web, tar));
    ctx.err(`sending capy-web (${size(statSync(tar).size)})`);
    there.put(tar, `${remoteDir(state)}/capy-web.tar.gz`);
    ctx.err(`installed ${there.web("install", web.hash, `${remoteDir(state)}/capy-web.tar.gz`).version}`);
  } finally {
    rmSync(tar, { force: true });
  }
}

/** Why that address cannot be given together with the key of the capy-web that listens on `port` there, if so. */
export function addressProblem(ctx, there, at, port, bind) {
  const url = new URL(at);
  const wanted = url.port || (url.protocol === "https:" ? "443" : "80");
  const { owner, open } = there.web("listener", wanted, wanted);
  // Below `open` only the system can put a server, such as a proxy with a user of its own.
  if (owner === "other" && Number(wanted) >= Number(open)) return `Port ${wanted} there belongs to another user, who would receive your key at ${at}`;
  if (owner === "mine" && wanted !== port) return `At ${at} there is another program of yours: this capy-web listens on port ${port}, publish that one`;
  // A proxy, also on the same port if capy-web only listens inside: nothing says to which port it leads, and somebody else can hold one that capy-web used before.
  const last = Math.min(Number(port) - 1, LAST_WEB_PORT);
  const inside = bind.startsWith("127.") || tunnelTarget(bind) === "[0000:0000:0000:0000:0000:0000:0000:0001]";
  if ((wanted !== port || inside) && last >= WEB_PORT && there.web("listener", String(WEB_PORT), String(last)).owner === "other") {
    return `Another user there listens on a port between ${WEB_PORT} and ${last}, and would receive your key if ${at} leads to it. This capy-web listens on port ${port}`;
  }
  return ctx.answers(at) ? null : `No capy-web answers at ${at}: check that port ${port} is published there`;
}

/** Where the tunnel goes, on the destination, to reach a server bound to that address. */
function tunnelTarget(bind) {
  if (bind === "0.0.0.0") return "127.0.0.1";
  if (bind === "::") return "[::1]";
  return bind.includes(":") ? `[${bind}]` : bind;
}

/** Starts capy-web there and tells the user, and only the user, how to open it. */
function openWeb(ctx, state, at = state.plan.web.at) {
  const { plan: p } = state;
  const there = machine(ctx.env, p.host);
  installWeb(ctx, state, there);
  // Here and not in the hand-off, so repeating `web` completes one that was cut. It never replaces a Space.
  const space = join(stateDir(ctx.env), state.id, "space.json");
  writeFileSync(space, spaceFile({ id: state.id, dir: p.dir, command: state.resume }), { mode: 0o600 });
  there.put(space, `${remoteDir(state)}/space.json`);
  there.web("space", spaceId(state.id), `${remoteDir(state)}/space.json`, p.web.running ? "join" : "own");
  // The key opens a shell there: it must not end in the agent's conversation, nor leave that machine for nothing.
  const reveal = ctx.ask ? "show" : "hide";
  const { bind = "127.0.0.1", port, token = "" } = p.web.running ? there.web("join", reveal) : there.web("start", p.web.hash, `${remoteDir(state)}/web`, reveal);
  if (!/^[1-9]\d{0,4}$/.test(port ?? "") || Number(port) > 65535 || !/^[0-9a-f:.]+$/.test(bind) || !(/^[\w-]{16,}$/.test(token) || (!token && (p.web.running || !ctx.ask)))) fail(`unexpected answer from the capy-web of ${p.host}`);
  if (!ctx.ask) return [`capy-web is running on ${p.host}. Its address holds a key, so it is only shown to the user, in a terminal:`, `  ${ctx.self} web${at && at !== p.web.at ? ` --web-at ${quote(at)}` : ""}`];
  const key = token ? `/#token=${token}` : "/";
  const care = token ? "which gives control of your terminals there (do not share it)" : "with the key you already use for that capy-web, which is not known here";
  const resumes = `The Space "${basename(p.dir)}" resumes the agent the first time it is opened. The agent may ask there whether you trust the folder.`;
  const problem = at ? addressProblem(ctx, there, at, port, bind) : null;
  if (at && !problem) return [`capy-web is running on ${p.host} and goes on when this machine is off. Open this address, ${care}:`, `  ${at}${key}`, resumes];
  const tables = ["tcp", "tcp6"].map((t) => (existsSync(`/proc/net/${t}`) ? readFileSync(`/proc/net/${t}`, "utf8") : "")).join("\n");
  const local = freePort(tables);
  return [
    ...(at ? [`${problem}. Meanwhile, through this machine:`] : []),
    `capy-web is running on ${p.host}. Leave this open in a terminal here:`,
    `  ${commandLine(["ssh", "-N", "-o", "ExitOnForwardFailure=yes", "-L", `${local}:${tunnelTarget(bind)}:${port}`, "--", p.host])}`,
    `and open this address, ${care}:`,
    `  http://127.0.0.1:${local}${key}`,
    "That address stops working when this machine is off; the agent goes on there.",
    ...(at ? [] : [`For one that keeps working, publish port ${port} of that machine, for example with Tailscale, and use: ${ctx.self} web --web-at <address>`]),
    resumes,
  ];
}

function web(ctx, argv) {
  const options = parseArgs(argv, { values: ["web-at"], switches: ["stop"] });
  const at = options["web-at"] ? cleanWebAddress(options["web-at"], ownAddresses()) : undefined;
  return locked(ctx, current(ctx), ["remote"], (state) => {
    if (!state.plan.web) fail("the approved plan does not include capy-web: it needs --web");
    if (options.stop && state.plan.web.running) fail(`the capy-web of ${state.plan.host} was already running and was not started by this skill: it is not stopped from here`);
    if (options.stop) {
      const { stopped } = machine(ctx.env, state.plan.host).web("stop", `${remoteDir(state)}/web`);
      ctx.out(stopped ? `capy-web stopped on ${state.plan.host}. The terminals there go on.` : `capy-web was not running on ${state.plan.host}.`);
    } else {
      if (at && clearText(at)) ctx.err(`${at} is not encrypted: anyone on that network could read the key`);
      ctx.out(openWeb(ctx, state, at).join("\n"));
    }
    return 0;
  });
}

function readNote(path) {
  const info = statSync(path, { throwIfNoEntry: false });
  if (!info?.isFile()) fail(`the note ${path} does not exist`);
  if (info.size > MAX_NOTE) fail(`the note is larger than ${size(MAX_NOTE)}`);
  return readFileSync(path, "utf8").trim() || fail("the note is empty");
}

function handoffNote(ctx, state, options) {
  if (state.plan.verify.length && !state.verified && !options.unverified) fail("the destination is not verified: run capy-delegate run until it passes, or ask the user and use --unverified");
  const note = readNote(resolve(ctx.cwd, options.note));
  writeFileSync(join(stateDir(ctx.env), state.id, "note.md"), `${note}\n`, { mode: 0o600 });
  save(ctx, { ...state, phase: "ready" });
  const next = state.plan.conversation ? "Finish your turn and ask the user to close this agent and run" : "Ask the user whether to hand the work over and, after they say yes, run";
  ctx.out(`The note is saved. ${next}, in ${state.root}:\n  ${ctx.self} handoff --finish`);
  return 0;
}

function requireClosed(on, agent, dir, options, where, flag = "--agent-closed") {
  if (options["agent-closed"]) return;
  const pids = on.agent("running", AGENTS[agent].program, dir).list("pid");
  if (pids.length) fail(`${AGENTS[agent].name} is still running in ${dir} ${where} (pid ${pids.join(", ")}): close it first, or use ${flag} if it is not this conversation`);
}

function resumeLine(plan, dir, prompt, env = {}) {
  const spec = AGENTS[plan.agent];
  const settings = Object.entries(env).map(([k, v]) => `${k}=${quote(v)} `).join("");
  return `cd ${quote(dir)} && ${settings}${commandLine(plan.conversation ? spec.resume(plan.conversation, prompt) : spec.fresh(prompt))}`;
}

function sendConversation(ctx, state, there) {
  const { agent, conversation, dir } = state.plan;
  const pack = join(stateDir(ctx.env), state.id, "conversation");
  try {
    const packed = machine(ctx.env).agent("pack", agent, conversation, pack, state.root);
    machine(ctx.env).sh(["tar", "-C", pack, "-cf", `${pack}.tar`, "."]);
    const target = `${remoteDir(state)}/conversation`;
    there.put(`${pack}.tar`, `${target}.tar`);
    there.sh(["sh", "-c", 'umask 077; rm -rf "$1" && mkdir "$1" && tar -C "$1" -xf "$1.tar" && rm "$1.tar"', "sh", target]);
    const placed = there.agent("install", agent, conversation, target, conversationPath(agent, packed.main, dir, conversation), knownSums(ctx, conversation), `${remoteDir(state)}/backup-conversation-${stamp(ctx)}`, dir);
    there.sh(["rm", "-rf", target]);
    return { main: packed.main, sums: [packed.sum, placed.sum] };
  } finally {
    rmSync(pack, { recursive: true, force: true });
    rmSync(`${pack}.tar`, { force: true });
  }
}

function handoffFinish(ctx, state, options) {
  const { plan: p } = state;
  const there = machine(ctx.env, p.host);
  requireClosed(machine(ctx.env), p.agent, state.root, options, "on this machine");
  const probed = probe(there, p.agent, p.dir);
  if (!probed.agent) fail(`${AGENTS[p.agent].name} is no longer installed on ${p.host}`);
  const now = machine(ctx.env).repo("state", state.root);
  const changed = state.included !== includeHash(state.root, p.include) || Object.keys(state.sent).some((k) => state.sent[k] !== now[k]) || state.refs !== machine(ctx.env).repoText("refs", state.root);
  let next = state;
  if (changed) {
    const { sent, refs, included } = transfer(ctx, state);
    next = { ...state, sent, refs, included };
    save(ctx, next);
  }
  if (p.conversation) {
    const { main, sums } = sendConversation(ctx, next, there);
    next = { ...next, conversationMain: main, sums: [...next.sums, ...sums] };
    save(ctx, next);
    // Before the work changes sides: if it cannot go on there, it goes on here.
    const { resumable, detail } = there.agent("resumable", p.agent, p.conversation, p.dir);
    if (resumable === "no") fail(`${AGENTS[p.agent].name} cannot resume the conversation on ${p.host}: ${detail}. The work is still here: continue it on this machine, or make a new plan with --note-only`);
    ctx.out(resumable === "yes" ? `Checked: ${AGENTS[p.agent].name} can resume the conversation on ${p.host}.` : `Could not check whether ${AGENTS[p.agent].name} resumes the conversation on ${p.host}: ${detail || "no clear answer"}. Its files arrived intact.`);
  }
  const note = `${remoteDir(state)}/note.md`;
  there.put(join(stateDir(ctx.env), state.id, "note.md"), note);
  const { gitdir } = there.repo("mark", p.dir, "remote", note);
  const command = resumeLine(p, p.dir, NOTE_PROMPT(`${gitdir}/capy-delegate/note.md`));
  next = { ...next, phase: "remote", resume: command };
  save(ctx, next);
  ctx.out([
    `The work is on ${p.host}. This copy stays as it is: do not continue it here until you bring it back.`,
    "",
    `In capy, open an SSH Space on ${p.host} at ${p.dir}, so the agent goes on when this machine is off, and run in its terminal:`,
    `  ${command}`,
    "",
    "To bring it back, close the agent there and run here:",
    `  ${ctx.self} back`,
  ].join("\n"));
  if (p.web) {
    try {
      ctx.out(["", "Or continue in a browser instead of that SSH Space, not in both:", ...openWeb(ctx, next)].join("\n"));
    } catch (e) {
      if (!(e instanceof DelegateError)) throw e;
      ctx.err(`The work did move, but capy-web did not start: ${e.message}\nTry again with: ${ctx.self} web`);
    }
  }
  return 0;
}

function handoff(ctx, argv) {
  const options = parseArgs(argv, { values: ["note"], switches: ["finish", "unverified", "agent-closed"] });
  const state = current(ctx);
  if (Boolean(options.note) === Boolean(options.finish)) fail("use handoff --note <file>, or handoff --finish");
  return locked(ctx, state, options.finish ? ["ready"] : ["sent", "ready"], (fresh) => (options.finish ? handoffFinish : handoffNote)(ctx, fresh, options));
}

const refMap = (text) => new Map(text.split("\n").filter(Boolean).map((l) => [l.slice(l.indexOf(" ") + 1), l.slice(0, l.indexOf(" "))]));

/** Whether both names cannot exist at once: git stores `a/b` inside `a`. */
const clash = (a, b) => a.startsWith(`${b}/`) || b.startsWith(`${a}/`);

/**
 * What to do with the branches and tags that come back; `sentRefs` is what both sides last had in
 * common. `replace` is possible only when nobody touched this copy: the same HEAD, index, files and
 * branches as then, and no rewritten history. `head` is the `{ ref, oid }` of the other side.
 */
export function returnPlan({ sent, sentRefs, nowState, nowRefs, remoteRefs, rewritten, head }) {
  const [was, now, theirs] = [refMap(sentRefs), refMap(nowRefs), refMap(remoteRefs)];
  const touched = Object.keys(sent).filter((k) => sent[k] !== nowState[k]);
  const update = [];
  const conflicts = [];
  for (const [ref, oid] of theirs) {
    if (!/^refs\/(heads|tags)\//.test(ref) || now.get(ref) === oid || was.get(ref) === oid) continue;
    const changedHere = now.has(ref) ? now.get(ref) !== was.get(ref) || rewritten.has(ref) : [...now.keys()].some((k) => clash(k, ref));
    (changedHere ? conflicts : update).push([oid, ref, now.has(ref)]);
  }
  // The branch in use there may be the one that only changed here.
  const lands = head.ref === "detached" || now.get(head.ref) === head.oid || [...update, ...conflicts].some(([, ref]) => ref === head.ref);
  if (!lands) conflicts.push([head.oid, head.ref]);
  const deleted = [...was.keys()].filter((ref) => /^refs\/(heads|tags)\//.test(ref) && !theirs.has(ref) && now.has(ref));
  return { replace: touched.length === 0 && conflicts.length === 0, touched, update, conflicts, deleted };
}

/** The new names of the refs that come back without touching the user's: "<oid> <name>" lines. */
export function separateRefs({ update, conflicts }, headRef, base) {
  const own = (ref) => ref.replace(/^refs\/(heads|tags)\//, `refs/$1/delegate/${base}-`);
  const moved = conflicts.filter(([, ref]) => ref !== headRef).map(([oid, ref]) => [oid, own(ref)]);
  const fresh = update.filter(([, ref]) => ref !== headRef).map(([oid, ref, exists]) => [oid, ref.startsWith("refs/tags/") && !exists ? ref : own(ref)]);
  return [...moved, ...fresh].map(([oid, ref]) => `${oid} ${ref}\n`).join("");
}

function rewrittenRefs(state, here, snap, remoteRefs, work) {
  const was = refMap(state.refs);
  const moved = [...refMap(remoteRefs)].filter(([ref, oid]) => ref.startsWith("refs/heads/") && was.has(ref) && was.get(ref) !== oid);
  const list = join(work, "moved");
  writeFileSync(list, moved.map(([ref, oid]) => `${was.get(ref)} ${oid} ${ref}\n`).join(""));
  return new Set(here.repo("rewritten", state.root, snap, list).list("rewritten"));
}

/** Files unpacked from the destination: only regular files at the paths that were asked for. */
function checkUnpacked(dir, paths) {
  const walk = (path) => readdirSync(join(dir, path)).flatMap((name) => {
    const child = path ? `${path}/${name}` : name;
    const info = lstatSync(join(dir, child));
    if (info.isDirectory()) return walk(child);
    if (agentCredentials(child)) fail(`${child} holds an agent's credentials and never travels`);
    return info.isFile() && paths.some((p) => child === p || child.startsWith(`${p}/`)) ? [insidePath(child)] : fail(`unexpected file from the destination: ${child}`);
  });
  return walk("");
}

/** Downloads the conversation, if it is not the one that already came back. Installs nothing. */
function fetchConversation(ctx, state, there, work) {
  const { agent, conversation, dir } = state.plan;
  const remote = `${remoteDir(state)}/conversation`;
  const packed = there.agent("pack", agent, conversation, remote, dir);
  if (packed.sum === state.conversationBack) {
    there.sh(["rm", "-rf", remote]);
    return null;
  }
  there.sh(["tar", "-C", remote, "-cf", `${remote}.tar`, "."]);
  const local = join(work, "conversation");
  there.get(`${remote}.tar`, `${local}.tar`);
  there.sh(["rm", "-rf", remote, `${remote}.tar`]);
  unpack(ctx.env, `${local}.tar`, local);
  checkUnpacked(local, ["main", "wal", "side", "notes"]);
  return { local, sum: packed.sum };
}

function placeConversation(ctx, state, { local, sum }) {
  const { agent, conversation } = state.plan;
  const placed = machine(ctx.env).agent("install", agent, conversation, local, state.conversationMain, knownSums(ctx, conversation), join(stateDir(ctx.env), state.id, `backup-conversation-${stamp(ctx)}`), state.root);
  const next = { ...state, sums: [...state.sums, sum, placed.sum], conversationBack: sum };
  save(ctx, next);
  return next;
}

/** Ignored files can come back only over ignored files, or where there is nothing: the rest belongs to git. */
function checkBackIncludes(ctx, there, state, include) {
  const { root } = state;
  // A rule for a folder (`data/`) only matches by name when the folder exists, but always matches what is inside.
  const ignored = (on, dir, path) => [path, `${path}/x`].some((p) => on.run(["git", "-C", dir, "check-ignore", "-q", "--", p]).code === 0);
  for (const path of include) {
    if (agentCredentials(path)) fail(`${path} holds an agent's credentials and never travels`);
    const tracked = gitLines(root, ctx.env, ["ls-files", "-z", "--", `:(literal)${path}`]).length > 0;
    if (!tracked && ignored(machine(ctx.env), root, path)) continue;
    if (tracked || !ignored(there, state.plan.dir, path)) fail(`${path} is not ignored by git: it comes back with the repository`);
    if (lstatSync(join(root, path), { throwIfNoEntry: false })) fail(`${path} exists here and only the other machine ignores it: rename yours first to bring that one`);
  }
}

/** Downloads the state of the destination and decides how it can come in. Changes no files or branches. */
function fetchBack(ctx, state, here, there, work) {
  const tips = join(work, "tips");
  const dir = `${remoteDir(state)}/out`;
  writeFileSync(tips, here.repoText("tips", state.root), { mode: 0o600 });
  there.put(tips, `${remoteDir(state)}/tips`);
  there.repo("snapshot", state.plan.dir, dir, `${remoteDir(state)}/tips`);
  const snap = join(work, "snap");
  for (const name of ["bundle", "manifest", "refs", "stashes"]) there.get(`${dir}/${name}`, join(snap, name));
  there.sh(["rm", "-rf", dir]);

  const incoming = here.repo("incoming", snap);
  const theirs = Object.fromEntries(["head_ref", "head_oid", "index_tree", "work_tree"].map((k) => [k, incoming[k]]));
  const remoteRefs = readFileSync(join(snap, "refs"), "utf8");
  const nowState = here.repo("state", state.root);
  const nowRefs = here.repoText("refs", state.root);
  const rewritten = rewrittenRefs(state, here, snap, remoteRefs, work);
  const decision = returnPlan({ sent: state.sent, sentRefs: state.refs, nowState, nowRefs, remoteRefs, rewritten, head: { ref: theirs.head_ref, oid: theirs.head_oid } });
  // The commits too: their message and author come back when the work arrives in a branch.
  const commits = readFileSync(join(snap, "manifest"), "utf8").split("\n").filter((l) => /^(index|work)_commit=/.test(l)).sort();
  const seen = createHash("sha256").update(JSON.stringify([theirs, commits, remoteRefs, readFileSync(join(snap, "stashes"), "utf8")])).digest("hex");
  const mine = new Set(gitLines(state.root, ctx.env, ["stash", "list", "-z", "--format=%H"]));
  const stashes = readFileSync(join(snap, "stashes"), "utf8").split("\n").filter((l) => l && !mine.has(l.split(" ")[0]));
  return { snap, theirs, remoteRefs, nowState, nowRefs, decision, stashes, seen };
}

/** Brings the git state in and remembers it at once, so repeating `back` neither redoes it nor misses newer work. */
function applyBack(ctx, state, here, work, found, base) {
  const { snap, theirs, remoteRefs, nowState, nowRefs, decision, seen } = found;
  if (!decision.replace) {
    const others = join(work, "others");
    writeFileSync(others, separateRefs(decision, theirs.head_ref, base));
    const made = here.repo("branches", state.root, snap, base, others);
    ctx.out(`Created: ${[...made.list("branch"), ...made.list("tag").map((t) => `tag ${t}`)].map(printable).join(", ")}`);
    const next = { ...state, gitBack: seen, rounds: (state.rounds ?? 0) + 1 };
    save(ctx, next);
    return next;
  }
  const still = here.repo("state", state.root);
  if (Object.keys(nowState).some((k) => nowState[k] !== still[k]) || nowRefs !== here.repoText("refs", state.root)) fail("this copy changed while waiting for the answer; your files were not touched: run back again");
  writeFileSync(join(snap, "refs"), decision.update.map(([oid, ref]) => `${oid} ${ref}\n`).join(""));
  const got = here.repo("restore", state.root, snap, stamp(ctx));
  for (const key of Object.keys(theirs)) if (got[key] !== theirs[key]) fail(`this copy does not match the destination (${key}); the previous state is in ${got.backup}`);
  // From now on both sides share this state, so a later attempt compares against it.
  const next = { ...state, sent: theirs, refs: remoteRefs, gitBack: seen, landed: true };
  save(ctx, next);
  const removed = got.list("removed");
  ctx.out([`Files updated. Before: ${got.backup}`, ...(removed.length ? ["New files of this copy that git no longer has there (deleted or now ignored), kept in that backup:", ...some(removed, (f) => `  ${printable(f)}`)] : [])].join("\n"));
  return next;
}

/** Downloads the approved ignored files, without placing them. */
function fetchIncluded(ctx, state, there, work, include) {
  const tar = `${remoteDir(state)}/include.tar`;
  const local = join(work, "include");
  there.sh(["tar", "-C", state.plan.dir, "-cf", tar, "--", ...include.map((i) => `./${i}`)]);
  there.get(tar, `${local}.tar`);
  there.sh(["rm", "-f", tar]);
  unpack(ctx.env, `${local}.tar`, local);
  checkUnpacked(local, include);
  return local;
}

function fileHash(path) {
  const hash = createHash("sha256");
  const chunk = Buffer.alloc(1024 * 1024);
  const fd = openSync(path, "r");
  try {
    for (let n; (n = readSync(fd, chunk, 0, chunk.length, null)) > 0; ) hash.update(chunk.subarray(0, n));
  } finally {
    closeSync(fd);
  }
  return hash.digest("hex");
}

/** What a downloaded folder or file holds, by name, content and whether it can run. */
function contentOf(path) {
  if (!path) return [];
  if (!statSync(path).isDirectory()) return [fileHash(path), statSync(path).mode & 0o111];
  return readdirSync(path).sort().map((name) => [name, contentOf(join(path, name))]);
}

function describeBack(state, { decision, stashes }, { done, base, conversation, include, among, noteBytes }) {
  const { plan: p } = state;
  const git = done
    ? ["The files and branches are already here from an earlier attempt; the rest is missing."]
    : [
      decision.replace
        ? `This copy did not change since it was sent: it will be updated (${decision.update.length} branches or tags), and what it replaces is kept in refs/capy-delegate/backup.`
        : `${decision.touched.length ? "This copy changed since it was sent" : "Some branches changed on both sides or were rewritten"}: your files and branches stay as they are, and the work comes in the branch delegate/${base}.`,
      ...some(decision.update, ([, ref]) => `  from there: ${printable(ref)}`),
      ...some(decision.conflicts, ([, ref]) => `  both sides: ${printable(ref)}`),
      ...some(decision.deleted, (ref) => `  deleted there, kept here: ${printable(ref)}`),
      ...some(stashes, (s) => `  stash from there: ${printable(s.slice(s.indexOf(" ") + 1))}`),
    ];
  return [
    `Bring back ${p.host}:${p.dir} to ${state.root}`,
    ...git,
    conversation ? "The conversation comes back too; the copy here is kept as a backup." : "The conversation does not come back.",
    ...(among ? [`The conversation changed there since the last attempt. opencode has to run inside ${state.root} to import it, and that folder already has the files from ${p.host}: review them first, above all opencode.json and .opencode.`] : []),
    ...include.map((i) => `Also ${printable(i)}, which git ignores; a different one here is kept as a backup.`),
    ...(noteBytes ? [`Also the note left there (${size(noteBytes)}), which the agent here will be told to read.`] : []),
  ].join("\n");
}

function back(ctx, argv) {
  const options = parseArgs(argv, { lists: ["include", "confirmed"], switches: ["skip-conversation", "agent-closed", "agent-closed-there"] });
  const include = options.include.map(insidePath);
  return locked(ctx, current(ctx), ["remote"], (state) => {
    const { plan: p } = state;
    const here = machine(ctx.env);
    const there = machine(ctx.env, p.host);
    checkBackIncludes(ctx, there, state, include);
    const marker = there.repo("marker", p.dir);
    if (marker.id !== state.id) fail(`${p.host}:${p.dir} holds another delegation (${marker.id || "none"})`);
    requireClosed(there, p.agent, p.dir, { "agent-closed": options["agent-closed-there"] }, `on ${p.host}`, "--agent-closed-there");
    requireClosed(here, p.agent, state.root, options, "on this machine");
    if (!probe(here, p.agent, state.root).agent) fail(`${AGENTS[p.agent].name} is not installed on this machine`);

    const work = join(stateDir(ctx.env), state.id, "back");
    rmSync(work, { recursive: true, force: true });
    mkdirSync(work, { recursive: true, mode: 0o700 });
    try {
      const found = fetchBack(ctx, state, here, there, work);
      const conversation = Boolean(p.conversation) && !options["skip-conversation"];
      const base = state.rounds ? `${state.id}-${state.rounds + 1}` : state.id;
      const done = state.gitBack === found.seen;
      // Everything is downloaded before asking: the answer is about these copies, and only they are used.
      const talk = conversation ? fetchConversation(ctx, state, there, work) : null;
      const files = include.length ? fetchIncluded(ctx, state, there, work, include) : null;
      const returned = `${marker.gitdir}/capy-delegate/return-note.md`;
      const hasNote = there.run(["sh", "-c", 'test -f "$1" && test "$(wc -c < "$1")" -le "$2"', "sh", returned, String(MAX_NOTE)]).code === 0;
      const incomingNote = hasNote ? join(work, "return-note.md") : null;
      if (hasNote) there.get(returned, incomingNote, MAX_NOTE);

      const among = Boolean(talk && state.landed && p.agent === "opencode");
      const summary = describeBack(state, found, { done, base, conversation, include, among, noteBytes: hasNote ? statSync(incomingNote).size : 0 });
      ctx.out(summary);
      confirm(ctx, "", among ? "import" : "yes", JSON.stringify([state.id, found.seen, summary, contentOf(talk?.local), contentOf(files), contentOf(incomingNote)]), options.confirmed);

      // The conversation goes first: opencode runs inside the project to import it, and it must not
      // load configuration that has just arrived and nobody has read.
      let next = talk ? placeConversation(ctx, state, talk) : state;
      if (!done) next = applyBack(ctx, next, here, work, found, base);
      if (files) here.repo("place", state.root, files, join(stateDir(ctx.env), state.id, `backup-files-${stamp(ctx)}`));

      const { gitdir } = here.repo("marker", state.root);
      const note = join(gitdir, "capy-delegate/return-note.md");
      if (hasNote) {
        mkdirSync(dirname(note), { recursive: true });
        copyFileSync(incomingNote, note);
        chmodSync(note, 0o600);
      }
      if (p.web) there.web("stop", `${remoteDir(state)}/web`, spaceId(state.id));
      there.repo("mark", p.dir, "returned");
      save(ctx, { ...next, phase: "returned" });
      const prompt = hasNote ? BACK_PROMPT(note) : "This work is back on the original machine. Check the state of the repository and continue.";
      ctx.out([
        `The work is back. The copy on ${p.host} was not deleted.`,
        ...(hasNote ? [`Note from the other side: ${note}`] : ["The agent there left no return note."]),
        ...(hasNote || conversation ? ["", "To continue:", `  ${resumeLine({ ...p, conversation: conversation ? p.conversation : null }, state.root, prompt, state.agentEnv)}`] : []),
      ].join("\n"));
      return 0;
    } finally {
      rmSync(work, { recursive: true, force: true });
    }
  });
}

function status(ctx, argv) {
  const options = parseArgs(argv, { switches: ["json"] });
  const root = repoRoot(ctx);
  const state = allStates(ctx.env).find((s) => s.root === root);
  if (!state) {
    ctx.out(options.json ? "null" : "This project has no delegations.");
    return 0;
  }
  const same = (now) => Object.keys(state.sent).every((k) => state.sent[k] === now[k]);
  const report = { id: state.id, phase: state.phase, host: state.plan.host, dir: state.plan.dir, agent: state.plan.agent, verified: Boolean(state.verified), changedHere: null, changedThere: null };
  if (state.sent && !CLOSED.includes(state.phase)) {
    report.changedHere = !same(machine(ctx.env).repo("state", root));
    try {
      report.changedThere = !same(machine(ctx.env, state.plan.host).repo("state", state.plan.dir));
    } catch (e) {
      report.error = e.message;
    }
  }
  const word = (v) => (v === null ? "unknown" : v ? "yes" : "no");
  ctx.out(options.json ? JSON.stringify(report, null, 2) : [`Delegation ${report.id}: ${report.phase}`, `${AGENTS[report.agent].name} -> ${report.host}:${report.dir}`, ...(state.sent ? [`Changed since it was sent: here ${word(report.changedHere)}, there ${word(report.changedThere)}`] : []), ...(report.error ? [report.error] : [])].join("\n"));
  return 0;
}

const COMMANDS = { check, plan, approve, send, run, handoff, back, web, status };

/** `ctx`: `{ env, cwd, out, err, ask, now, self }`; `ask` is null without a terminal. */
export function main(argv, given) {
  const [name, ...rest] = argv;
  // Much of what is shown comes from the other machine or from file names.
  const ctx = { answers: (at) => webAnswers(at, given.env), ...given, out: (text) => given.out(safeText(text)), err: (text) => given.err(safeText(text)) };
  if (!name || name === "help" || name === "--help" || name === "-h") {
    ctx.out(USAGE);
    return name ? 0 : 2;
  }
  try {
    return (Object.hasOwn(COMMANDS, name) ? COMMANDS[name] : fail(`unknown command ${name}`))(ctx, rest);
  } catch (e) {
    if (!(e instanceof DelegateError)) throw e;
    ctx.err(`capy-delegate: ${e.message}`);
    return 1;
  }
}

/** Asks on the terminal itself, so an answer cannot be piped in. */
function terminalAsk(question) {
  const fd = openSync("/dev/tty", "r+");
  try {
    process.stdout.write(question);
    const buffer = Buffer.alloc(1024);
    return buffer.toString("utf8", 0, readSync(fd, buffer, 0, buffer.length, null));
  } finally {
    closeSync(fd);
  }
}

if (process.argv[1] && realpathSync(process.argv[1]) === import.meta.filename) {
  process.exitCode = main(process.argv.slice(2), {
    env: process.env,
    cwd: process.cwd(),
    out: (text) => console.log(text),
    err: (text) => console.error(text),
    ask: process.stdin.isTTY && process.stdout.isTTY ? terminalAsk : null,
    now: () => Date.now(),
    self: commandLine([process.argv[1]]),
  });
}
