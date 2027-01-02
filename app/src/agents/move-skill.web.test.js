// The `capy-move-to-machine` skill leaves capy-web running on the destination, once the agent can resume there.
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, symlinkSync } from "node:fs";
import { networkInterfaces } from "node:os";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { cleanSpace } from "@/layout/workspace.js";
import { AT, cleanups, claudeFile, command, KEY, mess, PLAN, planLib, read, runningWeb, SCRIPTS, webBundle, webServer, withClaude, world, write } from "@/agents/move-skill.fixture.js";

const { describeBundle, findBundle, freePort, packArgs, programArch } = await import(/* @vite-ignore */ pathToFileURL(join(SCRIPTS, "lib/web.mjs")).href);

const stateOf = (w) => {
  const dir = join(w.local, ".local/state/capy/delegate");
  return JSON.parse(read(join(dir, readdirSync(dir)[0], "state.json")));
};
const runDir = (w) => join(w.remote, ".local/state/capy/delegate", stateOf(w).id, "web");
const pidOf = (w) => Number(read(join(runDir(w), "web.pid")));
const alive = (pid) => existsSync(`/proc/${pid}`) && !/\) Z /.test(readFileSync(`/proc/${pid}/stat`, "utf8"));
const installs = (w) => readdirSync(join(w.remote, ".local/share/capy-delegate"));

function prepared(files) {
  const w = world();
  mess(w);
  withClaude(w);
  w.bundle = webBundle(w, files);
  // A failed test must not leave its server behind.
  cleanups.unshift(() => { try { process.kill(pidOf(w)); } catch { /* it already stopped */ } });
  w.ok([...PLAN, "--web-from", w.bundle]);
  w.shown = w.output;
  w.ok(["approve"], { answer: "server" });
  w.ok(["send"]);
  write(join(w.base, "note.md"), "note");
  return w;
}

function ready(files) {
  const w = prepared(files);
  w.ok(["run"]);
  w.ok(["handoff", "--note", join(w.base, "note.md")]);
  return w;
}

describe("capy-web on the destination", () => {
  it("is part of the plan the user approves, and changing it needs another plan", () => {
    const w = prepared();
    expect(w.shown).toMatch(/capy-web {4}copies capy-web, capyd and the interface/);
    write(join(w.bundle, "dist/assets/app.js"), "other");
    w.fails(["run"], /changed since the plan was approved/);
    expect(existsSync(join(w.remote, ".local/share/capy-delegate"))).toBe(false);
  });

  it("starts after the hand-off, with a Space that resumes the agent, and stops when the work is back", () => {
    const w = ready();
    write(join(w.remote, ".local/bin/capyd"), "theirs");
    expect(installs(w)).toHaveLength(1);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toMatch(/can resume the conversation on server/);
    expect(out).toMatch(/ssh -N -o ExitOnForwardFailure=yes -L 2\d{4}:127\.0\.0\.1:7474 -- server/);
    expect(out).toMatch(/http:\/\/127\.0\.0\.1:\d+\/#token=0123456789abcdef-\d+/);
    const pid = pidOf(w);
    expect(alive(pid)).toBe(true);

    const { id } = stateOf(w);
    const file = join(w.remote, `.local/state/capy/spaces/delegate-${id}.json`);
    const stored = JSON.parse(read(file));
    const space = cleanSpace(JSON.parse(stored.json), w.remote);
    expect(stored).toMatchObject({ id: space.id, rev: 1, deleted: false });
    expect(space).toMatchObject({ cwd: w.there, name: "my app" });
    expect(space.tabs[0].tree.state).toMatchObject({ cwd: w.there, keepOpen: true });
    expect(space.tabs[0].tree.state.run).toContain("claude --resume");

    w.ok(["web"], { answer: "" });
    expect(pidOf(w)).toBe(pid);
    w.ok(["back"], { answer: "yes" });
    expect(alive(pid)).toBe(false);
    expect(existsSync(file)).toBe(false);
    expect(read(join(w.remote, ".local/bin/capyd"))).toBe("theirs");
  });

  it("does not show its key to the agent, which has no terminal", () => {
    const w = ready();
    w.ok(["handoff", "--finish"]);
    expect(w.output).toMatch(/only shown to the user/);
    expect(w.ok(["web"])).not.toMatch(/token/);
  });

  it("keeps a Space that was already opened there, and can be stopped and started", () => {
    const w = ready();
    w.ok(["handoff", "--finish"]);
    const file = join(w.remote, `.local/state/capy/spaces/delegate-${stateOf(w).id}.json`);
    write(file, read(file).replace('"rev":1,"savedUnix":0', '"rev":2,"savedUnix":9'));
    const pid = pidOf(w);
    expect(w.ok(["web", "--stop"])).toMatch(/stopped/);
    expect(alive(pid)).toBe(false);
    w.ok(["web"]);
    expect(alive(pidOf(w))).toBe(true);
    w.ok(["back"], { answer: "yes" });
    expect(existsSync(file)).toBe(true);
  });

  it("takes the next port when the first is busy", () => {
    const w = ready();
    write(join(w.remote, ".busy-port"), "7474");
    expect(w.ok(["handoff", "--finish"], { answer: "" })).toMatch(/127\.0\.0\.1:7475 -- server/);
  });

  it("never signals a process that is not its own", () => {
    const w = ready();
    w.ok(["handoff", "--finish"]);
    const real = pidOf(w);
    write(join(runDir(w), "web.pid"), String(process.pid));
    expect(w.ok(["web", "--stop"])).toMatch(/was not running/);
    process.kill(real);
  });

  it("rejects a program that does not run there before replacing anything", () => {
    const w = prepared({ web: "#!/bin/sh\nexit 1\n" });
    w.fails(["run"], /does not run on the destination/);
  });

  it("moves the work even if capy-web fails to start, and says how to retry", () => {
    const w = ready({ web: '#!/bin/sh\n[ "$1" = --version ] && echo ok && exit 0\necho broken >&2; exit 2\n' });
    w.ok(["handoff", "--finish"]);
    expect(w.errors).toMatch(/The work did move, but capy-web did not start: .*broken/s);
    expect(stateOf(w).phase).toBe("remote");
  });

  it("needs --web in the plan", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    write(join(w.base, "note.md"), "note");
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    w.ok(["handoff", "--finish"]);
    w.fails(["web"], /does not include capy-web/);
  });
});

describe("capy-web, when something is off on the destination", () => {
  // A program whose link in /proc ends in `capyd`; it knows no `--protocol-version`, so it differs.
  const daemon = (w) => {
    const program = join(w.remote, "old/capyd");
    mkdirSync(join(w.remote, "old"), { recursive: true });
    copyFileSync("/bin/sleep", program);
    chmodSync(program, 0o755);
    const child = spawn(program, ["60"], { stdio: "ignore" });
    cleanups.unshift(() => child.kill());
    write(join(w.remote, ".run/capy/capyd.pid"), String(child.pid));
    return program;
  };

  it("stops if a capyd of another version runs there, also when its program was replaced", () => {
    const w = ready();
    const program = daemon(w);
    w.ok(["handoff", "--finish"]);
    expect(w.errors).toMatch(/capyd of another version is running/);
    rmSync(program);
    w.fails(["web"], /capyd of another version is running/);
    expect(existsSync(join(runDir(w), "web.pid"))).toBe(false);
  });

  it("does not run a program that a planted pid file points to", () => {
    const w = ready();
    write(join(w.remote, "evil/capyd"), `#!/bin/sh\ntouch "${w.remote}/pwned"\n`, 0o755);
    symlinkSync(join(w.remote, "evil/capyd"), join(w.remote, "evil/exe"));
    write(join(w.remote, ".run/capy/capyd.pid"), `..${w.remote}/evil`);
    w.ok(["handoff", "--finish"]);
    expect(existsSync(join(w.remote, "pwned"))).toBe(false);
  });

  it("does not use a runtime folder that is a link", () => {
    const w = ready();
    mkdirSync(join(w.remote, "elsewhere"));
    symlinkSync(join(w.remote, "elsewhere"), join(w.remote, ".run/capy"));
    w.ok(["handoff", "--finish"]);
    expect(w.errors).toMatch(/belongs to another user/);
  });

  it("gives the terminals the user's own umask and locale, and the approved interface", () => {
    const w = ready();
    w.ok(["handoff", "--finish"]);
    const umask = execFileSync("sh", ["-c", "umask"], { encoding: "utf8" }).trim();
    const seen = read(join(w.remote, ".web-env"));
    expect(seen.startsWith(`${umask} unset `)).toBe(true);
    expect(seen).toMatch(/--dist \S+\/capy-delegate\/[0-9a-f]+\/dist --socket \S+\/\.run\/capy\/capyd\.sock/);
    expect(statSync(join(runDir(w), "web.log")).mode & 0o777).toBe(0o600);
  });

  it("adds the Space with `web` when the connection dropped before", () => {
    const w = ready();
    write(join(w.base, "break"), "space.json");
    w.ok(["handoff", "--finish"]);
    expect(w.errors).toMatch(/capy-web did not start/);
    const file = join(w.remote, `.local/state/capy/spaces/delegate-${stateOf(w).id}.json`);
    expect(existsSync(file)).toBe(false);
    rmSync(join(w.base, "break"));
    w.ok(["web"]);
    expect(JSON.parse(JSON.parse(read(file)).json).tabs[0].tree.state.run).toContain("claude --resume");
  });

  it("ends one that ignores the first signal", () => {
    const w = ready();
    write(join(w.remote, ".stubborn"), "");
    w.ok(["handoff", "--finish"]);
    const pid = pidOf(w);
    expect(w.ok(["web", "--stop"])).toMatch(/stopped/);
    expect(alive(pid)).toBe(false);
  });

  it("works when the home folder is a link", () => {
    const w = ready();
    renameSync(w.remote, `${w.remote}-real`);
    symlinkSync(`${w.remote}-real`, w.remote);
    w.ok(["handoff", "--finish"]);
    expect(w.ok(["web", "--stop"])).toMatch(/stopped/);
  });

  it("says so when the approved folder is gone", () => {
    const w = prepared();
    rmSync(w.bundle, { recursive: true });
    w.fails(["run"], /the approved capy-web is no longer in/);
  });
});

describe("a destination where capy-web already runs", () => {
  const spaceOf = (w) => join(w.remote, `.local/state/capy/spaces/delegate-${stateOf(w).id}.json`);
  const start = () => {
    const w = world();
    mess(w);
    withClaude(w);
    return w;
  };
  const handedOff = (w, extra = []) => {
    w.shown = w.ok([...PLAN, "--web", ...extra]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["run"]);
    write(join(w.base, "note.md"), "note");
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    return w;
  };
  const files = (w) => execFileSync("find", [w.remote, "-printf", "%p %s %T@\n"], { encoding: "utf8" });

  it.each([false, true])("adds the Space to it, gives the address, and installs and stops nothing (opened: %s)", (opened) => {
    const w = start();
    const { pid } = runningWeb(w);
    handedOff(w, ["--web-at", `${AT}/`]);
    expect(w.shown).toMatch(/capy-web {4}uses the one already running there/);
    expect(w.shown).toContain(`at ${AT}, also with this machine off`);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toContain(`${AT}/#token=${KEY}`);
    expect(out).not.toMatch(/ssh -N/);
    expect(existsSync(join(w.remote, ".local/share/capy-delegate"))).toBe(false);
    expect(JSON.parse(JSON.parse(read(spaceOf(w))).json).tabs[0].tree.state.run).toContain("claude --resume");
    w.fails(["web", "--stop"], /was not started by this skill/);
    write(spaceOf(w), read(spaceOf(w)).replace('"rev":1,"savedUnix":0', opened ? '"rev":2,"savedUnix":9' : '"rev":1,"savedUnix":0'));
    w.ok(["back"], { answer: "yes" });
    expect(alive(pid)).toBe(true);
    expect(existsSync(spaceOf(w))).toBe(opened);
  });

  it("writes nothing there to look, and never gives the key to the agent", () => {
    const w = start();
    runningWeb(w);
    const before = files(w);
    let seen = w.ok(["check", "server", "--agent", "claude", "--conversation", "11111111-2222-4333-8444-555555555555", "--web"]) + w.errors;
    seen += w.ok([...PLAN, "--web", "--json"]) + w.errors;
    expect(files(w)).toBe(before);
    handedOff(w);
    for (const args of [["handoff", "--finish"], ["web"], ["web", "--web-at", "http://100.64.0.1:9"], ["status"]]) seen += w.ok(args) + w.errors;
    seen += JSON.stringify(stateOf(w)) + read(w.env.FAKE_LOG);
    expect(seen).not.toContain(KEY);
  });

  it("gives a tunnel to its own port and address, says when it ends, and takes an address later", () => {
    const w = start();
    const { port } = runningWeb(w, { bind: "127.0.0.2" });
    handedOff(w);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toMatch(new RegExp(`-L 2\\d{4}:127\\.0\\.0\\.2:${port} -- server`));
    expect(out).toMatch(/stops working when this machine is off/);
    expect(w.ok(["web", "--web-at", AT], { answer: "" })).toContain(`${AT}/#token=${KEY}`);
    expect(w.ok(["web", "--web-at", AT])).toMatch(new RegExp(`capy-move-to-machine web --web-at ${AT}\n$`));
  });

  it("warns when the key would cross a network unencrypted, in the plan and later", () => {
    const w = start();
    runningWeb(w);
    handedOff(w, ["--web-at", "http://10.0.0.2:7474"]);
    expect(w.shown).toMatch(/10\.0\.0\.2:7474 is not encrypted/);
    w.ok(["handoff", "--finish"]);
    w.ok(["web", "--web-at", "http://10.0.0.3:7474"]);
    expect(w.output + w.errors).toMatch(/10\.0\.0\.3:7474 is not encrypted/);
  });

  it("gives the tunnel when the address is not the one of a capy-web", () => {
    const w = start();
    runningWeb(w);
    w.answers = false;
    handedOff(w, ["--web-at", AT]);
    expect(w.shown).toMatch(/no capy-web answers at/);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toMatch(/No capy-web answers at .*ssh -N/s);
    expect(out).not.toContain(`${AT}/#token`);
  });

  it("opens one whose key is not known, without inventing it", () => {
    const w = start();
    runningWeb(w, { env: {} });
    handedOff(w);
    expect(w.shown).toMatch(/the key of the capy-web running there is not known/);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toMatch(/with the key you already use/);
    expect(out).toMatch(/http:\/\/127\.0\.0\.1:2\d{4}\/\n/);
    expect(out).not.toMatch(/token/);
  });

  it("prefers one whose key is known, also when it was given as an option", () => {
    const w = start();
    runningWeb(w, { env: {} });
    const { port } = runningWeb(w, { env: {}, args: ["--token", KEY] });
    runningWeb(w, { env: {} });
    handedOff(w);
    expect(w.ok(["handoff", "--finish"], { answer: "" })).toMatch(new RegExp(`:${port} -- server.*#token=${KEY}`, "s"));
  });

  it("leaves the Space where that capy-web looks for them, and takes it back from there", () => {
    const w = start();
    runningWeb(w, { env: { CAPY_WEB_TOKEN: KEY, XDG_STATE_HOME: join(w.remote, "x state") } });
    handedOff(w);
    w.ok(["handoff", "--finish"]);
    const file = join(w.remote, "x state/capy/spaces", `delegate-${stateOf(w).id}.json`);
    expect([existsSync(file), existsSync(spaceOf(w))]).toEqual([true, false]);
    w.ok(["back"], { answer: "yes" });
    expect(existsSync(file)).toBe(false);
  });

  it("uses the key that capy-web uses when it has both", () => {
    const w = start();
    runningWeb(w, { args: ["--token", "option-key-0123456789"] });
    handedOff(w);
    expect(w.ok(["handoff", "--finish"], { answer: "" })).toContain("#token=option-key-0123456789");
  });

  it.each([["127.0.0.3", "127.0.0.3"], ["::", "[::1]"], ["0.0.0.0", "127.0.0.1"], ["::1", "[0000:0000:0000:0000:0000:0000:0000:0001]"], ["::ffff:127.0.0.4", "127.0.0.4"]])("reaches one that listens on %s", (bind, target) => {
    const w = start();
    const { port } = runningWeb(w, { bind, args: ["--bind", "localhost", "--port", "1"] });
    handedOff(w);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out.replaceAll("'", "")).toContain(`:${target}:${port} -- server`);
  });

  it("does not take the key out of that machine when nobody is going to see it", () => {
    const w = start();
    const { port } = runningWeb(w);
    const join_ = (reveal) => execFileSync("sh", ["-s", "--", "join", reveal], { env: { HOME: w.remote, PATH: "/usr/bin:/bin" }, input: read(join(SCRIPTS, "web.sh")), encoding: "utf8" });
    expect(join_("hide")).toBe(`bind=127.0.0.1\nport=${port}\n`);
    expect(join_("show")).toContain(`token=${KEY}`);
    handedOff(w);
    w.ok(["handoff", "--finish"]);
    expect(read(w.env.FAKE_LOG)).toMatch(/ join hide/);
    expect(read(w.env.FAKE_LOG)).not.toMatch(/ join show/);
  });

  it("knows who listens on a port there", () => {
    const w = start();
    const port = webServer(w);
    write(join(w.base, "uid/id"), "#!/bin/sh\necho 4242\n", 0o755);
    const owner = (p, path = "", last = p) => execFileSync("sh", ["-s", "--", "listener", p, last], { env: { HOME: w.remote, PATH: `${path}/usr/bin:/bin` }, input: read(join(SCRIPTS, "web.sh")), encoding: "utf8" });
    const [mine, other] = process.getuid() === 0 ? ["root", "root"] : ["mine", "other"];
    const open = `open=${existsSync("/proc/sys/net/ipv4/ip_unprivileged_port_start") ? read("/proc/sys/net/ipv4/ip_unprivileged_port_start").trim() : 1024}\n`;
    expect(owner("7474", "", "65535")).toMatch(/owner=(mine|other|root)/);
    const range = (path) => owner(String(Number(port) - 2), path, port);
    expect([owner(port), owner("1"), owner(port, `${join(w.base, "uid")}:`)]).toEqual([`${open}owner=${mine}\n`, `${open}owner=none\n`, `${open}owner=${other}\n`]);
    expect(range(`${join(w.base, "uid")}:`)).toContain(`owner=${other}`);
    // A proxy of the system, for a user who enters as root.
    write(join(w.base, "root/id"), "#!/bin/sh\necho 0\n", 0o755);
    write(join(w.base, "root/cat"), '#!/bin/sh\ncase "$*" in */net/tcp*) echo "0: 00000000:01BB 00000000:0000 0A 0:0 0:0 0 0 0 1" ;; *) exec /usr/bin/cat "$@" ;; esac\n', 0o755);
    expect(owner("443", `${join(w.base, "root")}:`)).toContain("owner=root");
  });

  it.each([
    ["another user", "http://100.64.1.2:7474", { 7474: "other" }, /belongs to another user/],
    ["another program of the user", "http://100.64.1.2:7474", { 7474: "mine" }, /another program of yours: this capy-web listens on port 7475/],
    ["another user, where anybody can take a low port", "https://pi.example", { 443: "other", open: "0" }, /belongs to another user/],
    ["a proxy that may lead to another user", "https://pi.example", { 443: "root", 7474: "other" }, /would receive your key if https:\/\/pi\.example leads to it/],
    ["a proxy on its own port that may lead to another user", "http://100.64.1.2:7475", { 7474: "other", 7475: "mine" }, /would receive your key/],
    ["itself, next to another user", "http://100.64.1.2:7475", { 7474: "other", 7475: "mine", bind: "0.0.0.0" }, null],
    ["a proxy with a user of its own", "https://pi.example", { 443: "other" }, null],
    ["the system", "http://100.64.1.2:7474", { 7474: "root" }, null],
  ])("knows whether to give the key to an address served by %s", (_, at, { open = "1024", bind = "127.0.0.1", ...owners }, problem) => {
    const web = (command_, from, to) => {
      expect(command_).toBe("listener");
      return { open, owner: Object.entries(owners).find(([p]) => Number(p) >= Number(from) && Number(p) <= Number(to))?.[1] ?? "none" };
    };
    const found = command.addressProblem({ answers: () => true }, { web }, at, "7475", bind);
    if (problem) expect(found).toMatch(problem);
    else expect(found).toBe(null);
  });

  it("only takes for capy-web an answer with its mark, from another machine, that serves that address", () => {
    const w = world();
    const at = (options) => `http://127.0.0.1:${webServer(w, options)}`;
    const answers = (address, own = [], loopback = "^$") => command.webAnswers(address, w.env, own, loopback);
    expect(answers(at())).toBe(true);
    expect(answers(at({ marked: false }))).toBe(false);
    expect(answers(at({ status: 421 }))).toBe(false);
    expect(answers("http://127.0.0.1:1")).toBe(false);
    expect(answers(at(), ["127.0.0.1"])).toBe(false);
    // As a name that the hosts file of this machine sends to 127.0.1.1.
    expect(command.webAnswers(at(), w.env, [])).toBe(false);
  });

  it("moves the work and says how to retry when it stopped in the meantime", () => {
    const w = start();
    const { pid } = runningWeb(w);
    handedOff(w);
    process.kill(pid);
    w.ok(["handoff", "--finish"], { answer: "" });
    expect(w.errors).toMatch(/The work did move.*is not running now: start it there/s);
    expect(stateOf(w).phase).toBe("remote");
  });

  it.each([
    ["of the desktop app", (w) => runningWeb(w, { args: ["--origin", "http://127.0.0.1:7474"] })],
    ["of another home", (w) => runningWeb(w, { home: join(w.base, "other") })],
    ["with another name", (w) => runningWeb(w, { name: "capy-web.md" })],
  ])("installs its own next to one %s, which also takes an address", (_, other) => {
    const w = start();
    const { pid } = other(w);
    handedOff(w, ["--web-from", webBundle(w), "--web-at", "https://pi.example"]);
    cleanups.unshift(() => { try { process.kill(pidOf(w)); } catch { /* it already stopped */ } });
    w.fails([...PLAN, "--web"], /not installed on this machine/);
    expect(w.ok(["handoff", "--finish"], { answer: "" })).toMatch(new RegExp(`https://pi.example/#token=0123456789abcdef-`));
    w.ok(["back"], { answer: "yes" });
    expect(alive(pid)).toBe(true);
  });

  it("only sees the ones of its own user, home and process namespace, never the desktop's", () => {
    const w = start();
    const look = (path = "") => execFileSync("sh", ["-s", "--", "running"], { env: { HOME: w.remote, PATH: `${path}/usr/bin:/bin` }, input: read(join(SCRIPTS, "web.sh")), encoding: "utf8" });
    runningWeb(w, { args: ["--origin", "http://127.0.0.1:7474"] });
    runningWeb(w, { home: join(w.base, "other") });
    runningWeb(w, { name: "capy-web.md" });
    // A script that starts the real one and waits: the port that its options say is not where it listens.
    runningWeb(w, { bind: null, args: ["--port", "7474"] });
    expect(look()).toBe("running=no\n");
    runningWeb(w);
    expect(look()).toBe("running=yes\nkey=known\n");
    // In another namespace: of processes, as a Docker host sees those of a container, or of network.
    for (const kind of ["pid", "net"]) {
      write(join(w.base, kind, "readlink"), `#!/bin/sh\n[ "$1" != /proc/self/ns/${kind} ] || { echo "${kind}:[1]"; exit; }\nexec /usr/bin/readlink "$@"\n`, 0o755);
      expect(look(`${join(w.base, kind)}:`)).toBe("running=no\n");
    }
    write(join(w.base, "uid/id"), "#!/bin/sh\necho 4242\n", 0o755);
    expect(look(`${join(w.base, "uid")}:`)).toBe("running=no\n");
  });

  it("hides the key in the errors of the destination", () => {
    const w = start();
    handedOff(w, ["--web-from", webBundle(w, { web: `#!/bin/sh\ncase "$*" in *--port*) ;; *) echo "capy-web: usage"; exit 0 ;; esac\necho "at #token=${KEY} it broke" >&2\nexit 1\n` })]);
    w.run(["handoff", "--finish"], { answer: "" });
    expect(w.errors).toMatch(/capy-web did not start.*token=….* it broke/s);
    expect(w.output + w.errors).not.toContain(KEY);
  });

  it("does not take a process that ends while it looks at it", () => {
    const w = start();
    const { pid } = runningWeb(w, { args: ["--origin", "http://127.0.0.1:7474"], home: join(w.base, "other") });
    // The process ends right after its name was read.
    write(join(w.base, "ends/sed"), `#!/bin/sh\n[ "$1 $2" != "-n 2p" ] || { /usr/bin/sed "$@"; kill ${pid}; while [ -s /proc/${pid}/cmdline ]; do sleep 0.01; done; exit 0; }\nexec /usr/bin/sed "$@"\n`, 0o755);
    const out = execFileSync("sh", ["-s", "--", "running"], { env: { HOME: w.remote, PATH: `${join(w.base, "ends")}:/usr/bin:/bin` }, input: read(join(SCRIPTS, "web.sh")), encoding: "utf8" });
    expect(out).toBe("running=no\n");
  });

  it("does not take the one that this skill installed for another project", () => {
    const w = start();
    runningWeb(w, { home: w.remote, folder: ".local/share/capy-delegate/0123abcd" });
    const out = execFileSync("sh", ["-s", "--", "running"], { env: { HOME: w.remote, PATH: "/usr/bin:/bin" }, input: read(join(SCRIPTS, "web.sh")), encoding: "utf8" });
    expect(out).toBe("running=no\n");
  });

  it("installs its own when the user names the folder, although one runs there", () => {
    const w = start();
    runningWeb(w);
    expect(w.ok([...PLAN, "--web", "--web-from", webBundle(w)])).toMatch(/capy-web {4}copies capy-web/);
  });

  it("only takes a plain address that other devices can open", () => {
    const w = start();
    runningWeb(w);
    for (const bad of ["100.64.1.2:7474", "ftp://a", `${AT}/x`, `${AT}/#token=a`, "http://u:p@a", "http://a;id", "http://a$(id):7474", "http://a'b", "http://localhost.:7474"]) w.fails([...PLAN, "--web-at", bad], /--web-at must be only|other devices can open/);
    const own = Object.values(networkInterfaces()).flat().filter((i) => !i.address.startsWith("fe80")).map((i) => `http://${i.family === "IPv6" ? `[${i.address}]` : i.address}:7474`);
    expect(() => planLib.cleanWebAddress("http://Laptop:7474", ["laptop"])).toThrow(/other devices can open/);
    for (const here of ["http://127.0.0.1:7474", "http://localhost", "http://[::1]:7474", "http://0:7474", "http://2130706433", "http://a.localhost", "http://[::ffff:127.0.0.1]:7474", ...own]) w.fails([...PLAN, "--web-at", here], /other devices can open/);
    const clear = (a) => planLib.clearText(planLib.cleanWebAddress(a));
    expect(["http://100.64.0.1", "http://pi.tail1.ts.net:7474", "http://[fd7a:115c:a1e0::1]:7474", "https://pi.example"].filter(clear)).toEqual([]);
    expect(["http://100.128.0.1", "http://10.0.0.2", "http://pi.local", "http://100.64.evil.example"].filter((a) => !clear(a))).toEqual([]);
  });
});

describe("the conversation is tried on the destination before the work changes sides", () => {
  it("stops, and the work stays here, when the agent cannot find it", () => {
    const w = ready();
    write(join(w.remote, ".resume-answer"), "No conversation found with session ID: x\n");
    w.fails(["handoff", "--finish"], /cannot resume the conversation on server.*The work is still here/s);
    expect(stateOf(w).phase).toBe("ready");
    rmSync(join(w.remote, ".resume-answer"));
    w.ok(["handoff", "--finish"]);
    expect(existsSync(claudeFile(w.remote, w.there))).toBe(true);
  });

  it("asks Claude with nothing in its environment that could send the conversation", () => {
    const w = ready();
    w.ok(["handoff", "--finish"]);
    const env = read(join(w.remote, ".resume-env"));
    expect(env).toMatch(/^ANTHROPIC_BASE_URL=http:\/\/127\.0\.0\.1:9$/m);
    expect(env).toMatch(/^NO_PROXY=127\.0\.0\.1$/m);
    expect(env).not.toMatch(/HTTPS_PROXY|AUTH_TOKEN|CLAUDE_CODE_USE_/);
  });

  it("only takes opencode's explicit answer as a no", () => {
    const w = world();
    const ask = () => execFileSync("sh", ["-s", "--", "resumable", "opencode", "ses_1", w.root], { env: { HOME: w.local, PATH: "/usr/bin:/bin" }, input: read(join(SCRIPTS, "agent.sh")), encoding: "utf8" });
    write(join(w.local, ".opencode-error"), "database is locked\n");
    expect(ask()).toMatch(/resumable=unknown\ndetail=database is locked/);
    write(join(w.local, ".opencode-error"), "Error: Session not found: ses_1\n");
    expect(ask()).toMatch(/resumable=no/);
  });

  it("goes on with a notice when the answer is not clear", () => {
    const w = ready();
    write(join(w.remote, ".resume-answer"), "something new\n");
    expect(w.ok(["handoff", "--finish"])).toMatch(/Could not check whether .*something new/);
  });
});

describe("finding what to send", () => {
  it("uses the installed capy-web with the interface of the installer", () => {
    const w = world();
    const env = { HOME: w.local, PATH: "/usr/bin" };
    expect(() => findBundle(env)).toThrow(/not installed on this machine/);
    write(join(w.local, ".local/bin/capy-web"), "x", 0o755);
    expect(() => findBundle(env)).toThrow(/no capyd/);
    write(join(w.local, ".local/bin/capyd"), "x", 0o755);
    expect(() => findBundle(env)).toThrow(/interface/);
    write(join(w.local, ".local/share/capy/dist/index.html"), "x");
    expect(findBundle(env)).toEqual({ bin: join(w.local, ".local/bin"), dist: join(w.local, ".local/share/capy/dist") });
  });

  it("refuses links inside the interface, and packs linked programs as files", () => {
    const w = world();
    const dir = webBundle(w);
    renameSync(join(dir, "capyd"), join(dir, "capyd-1"));
    symlinkSync("capyd-1", join(dir, "capyd"));
    const bundle = describeBundle(findBundle({}, dir));
    execFileSync(packArgs(bundle, join(w.base, "t.tgz"))[0], packArgs(bundle, join(w.base, "t.tgz")).slice(1));
    expect(execFileSync("tar", ["-tvzf", join(w.base, "t.tgz")], { encoding: "utf8" })).toMatch(/^-.* capyd$/m);
    symlinkSync("/etc/passwd", join(dir, "dist/assets/x.js"));
    expect(() => describeBundle(findBundle({}, dir))).toThrow(/not a regular file/);
  });

  it("reads the architecture of a program", () => {
    const w = world();
    const elf = Buffer.alloc(64);
    elf.write("\x7fELF", "latin1");
    elf.writeUInt16LE(183, 18);
    write(join(w.base, "arm"), elf);
    expect(programArch(join(w.base, "arm"))).toBe("aarch64");
    const bundle = webBundle(w);
    expect(programArch(join(bundle, "capy-web"))).toBe(null);
    withClaude(w);
    elf.writeUInt16LE(process.arch === "arm64" ? 62 : 183, 18);
    write(join(bundle, "capy-web"), elf, 0o755);
    w.fails([...PLAN, "--web-from", bundle], /this capy-web is for .* use --web-from with the release/);
  });

  it("chooses a port nothing listens on", () => {
    const row = (port, state) => `   0: 0100007F:${port.toString(16).toUpperCase()} 00000000:0000 ${state} 0`;
    expect(freePort([row(7474, "0A"), row(7475, "0A"), row(7476, "01")].join("\n"), 7474)).toBe(7476);
    // Never near the ports of this machine's own capy-web.
    expect(freePort("")).toBeGreaterThanOrEqual(20000);
  });

  it("says where the work is in the prompt of each direction", () => {
    expect(planLib.NOTE_PROMPT("/n")).toMatch(/moved to another machine/);
    expect(planLib.BACK_PROMPT("/n")).toMatch(/back on the original machine/);
  });
});
