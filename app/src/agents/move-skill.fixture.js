// The `capy-move-to-machine` skill, end to end: two "machines" are two home folders, and `ssh` is a stand-in
// that joins its arguments and hands them to a shell exactly as OpenSSH does. The tests are split in
// several files so they run in parallel; `move-skill.ssh` uses a real sshd.
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, existsSync, mkdirSync, mkdtempSync, readFileSync, realpathSync, renameSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { _createServerHandle as createServerHandle, isIPv6 } from "node:net";
import { dirname, join } from "node:path";
import { pathToFileURL } from "node:url";
import { afterEach, expect, vi } from "vitest";

vi.setConfig({ testTimeout: 60_000 });

export const SCRIPTS = join(import.meta.dirname, "../../../skills/capy-move-to-machine/scripts");
const load = (file) => import(/* @vite-ignore */ pathToFileURL(join(SCRIPTS, file)).href);
export const command = await load("capy-move-to-machine.mjs");
export const { main, returnPlan, separateRefs } = command;
export const planLib = await load("lib/plan.mjs");
export const remoteLib = await load("lib/remote.mjs");

export const ID = "11111111-2222-4333-8444-555555555555";
export const cleanups = [];
afterEach(() => cleanups.splice(0).forEach((fn) => fn()));

export const write = (path, text, mode) => {
  mkdirSync(dirname(path), { recursive: true });
  writeFileSync(path, text);
  if (mode) chmodSync(path, mode);
};
export const read = (path) => readFileSync(path, "utf8");

// FAKE_BREAK holds a text: a command containing it never runs. FAKE_LOSE: it runs, but its answer is
// lost. FAKE_TAMPER is a script the hostile server runs over the snapshot it is about to return.
const FAKE_SSH = `#!/bin/sh
echo "$*" >> "$FAKE_LOG"
while [ "$1" != -- ]; do shift; done
shift 2
[ ! -e "$FAKE_DOWN" ] || { echo "Connection refused" >&2; exit 255; }
if [ -n "$FAKE_BREAK" ] && [ -e "$FAKE_BREAK" ]; then case "$*" in *"$(cat "$FAKE_BREAK")"*) exit 255 ;; esac; fi
cd "$FAKE_HOME" || exit 1
env -i HOME="$FAKE_HOME" PATH=/usr/bin:/bin SHELL=/bin/sh XDG_RUNTIME_DIR="$FAKE_HOME/.run" HTTPS_PROXY=http://proxy.invalid ANTHROPIC_AUTH_TOKEN=real CLAUDE_CODE_USE_BEDROCK=1 sh -c "$*"
code=$?
case "$*" in *" snapshot "*) [ ! -e "$FAKE_TAMPER" ] || sh "$FAKE_TAMPER" .local/state/capy/delegate/*/out </dev/null >/dev/null ;; esac
if [ -e "$FAKE_LOSE" ]; then case "$*" in *"$(cat "$FAKE_LOSE")"*) exit 255 ;; esac; fi
exit $code
`;

const FAKE_AGENT = `#!/bin/sh
name=\${0##*/}
store=$HOME/.fake-opencode
case "$name $*" in
  *--version) echo "$name $(cat "$HOME/.agent-version" 2>/dev/null || echo 2.1.0)" ;;
  "claude -p "*"--resume "*) env > "$HOME/.resume-env"; cat "$HOME/.resume-answer" 2>/dev/null || echo "API Error: Connection refused (ECONNREFUSED)" ;;
  "opencode --help") echo "  --standalone  Run with a private server" ;;
  "claude auth status" | "codex login status" | "agy login --status") [ -e "$HOME/.signed-in" ] ;;
  "opencode auth list --standalone") [ -e "$HOME/.signed-in" ] && echo anthropic || echo "No authenticated integrations" ;;
  "agy conversations list") cat "$HOME/.agy-list" 2>/dev/null || : ;;
  "opencode session export "*) [ ! -e "$HOME/.opencode-error" ] || { cat "$HOME/.opencode-error" >&2; exit 1; }
    [ "$(cat "$store/$3.dir" 2>/dev/null || pwd -P)" = "$(pwd -P)" ] && cat "$store/$3.json" 2>/dev/null ;;
  "opencode session delete "*) rm "$store/$3.json" ;;
  "opencode session import --directory "*)
    id=$(sed -n 's/.*"id":"\\([^"]*\\)".*/\\1/p' "$5")
    if [ -e "$store/$id.json" ]; then echo "Session already exists"; exit 0; fi
    mkdir -p "$store"; echo "$4" > "$store/$id.dir"
    # Like a real store, it does not give back the same bytes it was given.
    { grep -v '^{"folder"' "$5"; echo "{\\"folder\\":\\"$4\\"}"; } > "$store/$id.json" ;;
  *) exit 9 ;;
esac
`;

export function world({ agents = ["claude", "codex", "opencode", "agy"], remoteAgents = agents, project = "work/my app" } = {}) {
  const base = realpathSync(mkdtempSync(join(tmpdir(), "delegate-")));
  cleanups.push(() => rmSync(base, { recursive: true, force: true }));
  const [local, remote] = [join(base, "laptop"), join(base, "server")];
  const root = join(local, project);
  write(join(base, "bin/ssh"), FAKE_SSH, 0o755);
  mkdirSync(join(remote, ".run"), { recursive: true });
  for (const [home, list] of [[local, agents], [remote, remoteAgents]]) {
    write(join(home, ".signed-in"), "");
    for (const a of list) write(join(home, ".local/bin", a), FAKE_AGENT, 0o755);
  }
  const env = {
    HOME: local, PATH: `${join(base, "bin")}:/usr/bin:/bin`, SHELL: "/bin/sh", FAKE_HOME: remote, FAKE_LOG: join(base, "ssh.log"), FAKE_DOWN: join(base, "down"), FAKE_BREAK: join(base, "break"), FAKE_LOSE: join(base, "lose"), FAKE_TAMPER: join(base, "tamper"),
    GIT_CONFIG_GLOBAL: "/dev/null", GIT_AUTHOR_NAME: "t", GIT_AUTHOR_EMAIL: "t@t", GIT_COMMITTER_NAME: "t", GIT_COMMITTER_EMAIL: "t@t",
  };
  const gitIn = (dir) => (...args) => execFileSync("git", ["-C", dir, ...args], { env, encoding: "utf8", stdio: ["pipe", "pipe", "pipe"] });
  let clock = Date.UTC(2026, 0, 1);
  const w = {
    base, local, remote, root, env, there: join(remote, project), git: gitIn(root), gitIn, answers: true, output: "", errors: "",
    run(args, { answer = null, cwd = root, extra = {} } = {}) {
      w.output = "";
      w.errors = "";
      return main(args, { env: { ...env, ...extra }, cwd, out: (t) => (w.output += `${t}\n`), err: (t) => (w.errors += `${t}\n`), ask: answer === null ? null : () => (typeof answer === "function" ? answer() : answer), now: () => (clock += 1000), self: "capy-move-to-machine", answers: () => w.answers });
    },
    ok(args, options) {
      const code = w.run(args, options);
      expect(`${code} ${w.errors}`).toMatch(/^0 /);
      return w.output;
    },
    fails(args, pattern, options) {
      expect(w.run(args, options)).not.toBe(0);
      expect(w.errors).toMatch(pattern);
    },
  };
  mkdirSync(root, { recursive: true });
  w.git("init", "-q", "-b", "main");
  write(join(root, "a.txt"), "1\n2\n3\n4\n5\n6\n7\n8\n9\n");
  write(join(root, "gone.txt"), "x\n");
  write(join(root, "bin.dat"), Buffer.from([0, 1, 2, 255]));
  write(join(root, ".gitignore"), "ignored/\n.env\n");
  w.git("add", ".");
  w.git("commit", "-qm", "first");
  return w;
}

/** Commits, two stashes, staged and unstaged changes, deletions, modes, links and odd names. */
export function mess(w) {
  w.git("branch", "other");
  w.git("tag", "-a", "v1", "-m", "one");
  write(join(w.root, "a.txt"), "stash one\n");
  w.git("stash", "-q");
  write(join(w.root, "a.txt"), "stash two\n");
  write(join(w.root, "only-in-stash"), "u\n");
  w.git("stash", "push", "-qu", "-m", "second stash");
  w.git("switch", "-qc", "feat/x");
  write(join(w.root, "b.txt"), "b\n");
  w.git("add", "b.txt");
  w.git("commit", "-qm", "unpushed");
  write(join(w.root, "a.txt"), "ONE\n2\n3\n4\n5\n6\n7\n8\n9\n");
  w.git("add", "a.txt");
  write(join(w.root, "a.txt"), "ONE\n2\n3\n4\n5\n6\n7\n8\nNINE\n");
  rmSync(join(w.root, "gone.txt"));
  chmodSync(join(w.root, "b.txt"), 0o755);
  write(join(w.root, "bin.dat"), Buffer.from([9, 0, 9]));
  write(join(w.root, "new dir/ñandú 'q'.txt"), "new\n");
  symlinkSync("a.txt", join(w.root, "link"));
  write(join(w.root, ".env"), "SECRET=1\n");
  write(join(w.root, "ignored/cache"), "c\n");
}

// Like the real one: it prints its address, stays in the foreground and leaves on SIGTERM.
const FAKE_WEB = `#!/bin/sh
[ "$1" != --version ] || { echo "capy-web 9.9.9"; exit 0; }
if [ "$4" = "$(cat "$HOME/.busy-port" 2>/dev/null)" ]; then echo "Address already in use (os error 98)" >&2; exit 2; fi
echo "$(umask) \${LC_ALL-unset} $*" > "$HOME/.web-env"
[ ! -e "$HOME/.stubborn" ] || trap '' TERM
echo "capy-web escuchando en http://127.0.0.1:$4"
echo "  http://127.0.0.1:$4/#token=0123456789abcdef-$$"
while :; do sleep 0.1; done
`;

/** A release of capy-web unpacked in a folder of the laptop. */
export function webBundle(w, files = {}) {
  const dir = join(w.base, "bundle");
  write(join(dir, "capy-web"), files.web ?? FAKE_WEB, 0o755);
  write(join(dir, "capyd"), "#!/bin/sh\necho 4\n", 0o755);
  write(join(dir, "dist/index.html"), "<html></html>");
  write(join(dir, "dist/assets/app.js"), "1");
  return dir;
}

export const KEY = "fedcba9876543210";

/**
 * A capy-web that somebody keeps running on the destination, installed by other means. It listens
 * on `bind` (null: it does not), on a free port, whatever its options say.
 */
export function runningWeb(w, { args = [], env = { CAPY_WEB_TOKEN: KEY }, home = w.remote, name = "capy-web", folder = "apps", bind = "127.0.0.1" } = {}) {
  const program = join(home, folder, name);
  // Replaced at once: a shell that was just started here may still have to read it, and an empty script ends.
  write(`${program}.part`, "#!/bin/sh\nwhile :; do sleep 0.1; done\n", 0o755);
  renameSync(`${program}.part`, program);
  // The script inherits a socket that is already open, because it cannot open one itself.
  const socket = bind && createServerHandle(bind, 0, isIPv6(bind) ? 6 : 4);
  const at = {};
  if (socket) {
    socket.listen(1);
    socket.getsockname(at);
  }
  const child = spawn(program, args, { stdio: ["ignore", "ignore", "ignore", ...(socket ? [socket.fd] : [])], env: { HOME: home, PATH: "/usr/bin:/bin", ...env } });
  if (socket) socket.close();
  cleanups.unshift(() => child.kill());
  // Until the shell replaces the forked process, its command line is still the one of the tests.
  const deadline = Date.now() + 5000;
  while (!readFileSync(`/proc/${child.pid}/cmdline`, "utf8").includes(program) && Date.now() < deadline);
  return { pid: child.pid, port: at.port };
}

/** Where other devices reach the capy-web of the destination. Whether it answers is `w.answers`. */
export const AT = "http://100.64.1.2:9";

/** A web server on this machine, in another process because the command does not yield. Returns its port. */
export function webServer(w, { status = 405, marked = true } = {}) {
  const file = join(w.base, `port-${status}-${marked}`);
  const code = `const s = require("http").createServer((q, r) => { r.writeHead(${status}, ${marked ? '{ "X-Capy-Web": "1" }' : "{}"}); r.end(); }).listen(0, "127.0.0.1", () => { require("fs").writeFileSync(process.argv[1] + ".part", String(s.address().port)); require("fs").renameSync(process.argv[1] + ".part", process.argv[1]); })`;
  const child = spawn(process.execPath, ["-e", code, file], { stdio: "ignore" });
  cleanups.unshift(() => child.kill());
  const deadline = Date.now() + 10_000;
  while (!existsSync(file) && Date.now() < deadline) execFileSync("sleep", ["0.05"]);
  return read(file);
}

export const picture = (w, dir) => {
  const git = w.gitIn(dir);
  return {
    status: git("status", "--porcelain=v2", "-z"),
    staged: git("diff", "--cached", "--binary"),
    unstaged: git("diff", "--binary"),
    stashes: git("stash", "list", "--format=%H %gs"),
    refs: git("for-each-ref", "--format=%(refname) %(objectname)", "refs/heads", "refs/tags"),
    head: git("symbolic-ref", "HEAD"),
    link: existsSync(join(dir, "link")) ? git("hash-object", "link") : null,
  };
};

export const claudeFile = (home, dir, id = ID) => join(home, ".claude/projects", dir.replace(/[^A-Za-z0-9]/g, "-"), `${id}.jsonl`);
export const PLAN = ["plan", "server", "--agent", "claude", "--conversation", ID, "--task", "finish the login"];

export function withClaude(w, dir = w.root) {
  write(claudeFile(w.local, dir), '{"n":1}\n');
  write(join(dirname(claudeFile(w.local, dir)), ID, "subagents/s1.jsonl"), "sub\n");
}

export function delegated(options, setup = mess, extra = []) {
  const w = world(options);
  setup(w);
  withClaude(w);
  w.ok([...PLAN, "--verify", "test -f a.txt", ...extra]);
  w.ok(["approve"], { answer: "server" });
  w.ok(["send"]);
  w.ok(["run"]);
  write(join(w.base, "note.md"), "Two tests are left.");
  w.ok(["handoff", "--note", join(w.base, "note.md")]);
  w.ok(["handoff", "--finish"]);
  return w;
}
