// The `capy-delegate` skill leaves capy-web running on the destination, once the agent can resume there.
import { execFileSync, spawn } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, mkdirSync, readdirSync, readFileSync, renameSync, rmSync, statSync, symlinkSync } from "node:fs";
import { join } from "node:path";
import { pathToFileURL } from "node:url";
import { describe, expect, it } from "vitest";
import { cleanSpace } from "@/layout/workspace.js";
import { cleanups, claudeFile, mess, PLAN, planLib, read, SCRIPTS, webBundle, webService, withClaude, world, write } from "@/agents/delegate-skill.fixture.js";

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

describe("a container that already runs capy-web", () => {
  const AT = "http://100.75.1.2:7474";
  const spaceOf = (w) => join(w.remote, `.local/state/capy/spaces/delegate-${stateOf(w).id}.json`);
  const planned = (extra = [], service = {}) => {
    const w = world();
    mess(w);
    withClaude(w);
    w.pid = webService(w, service);
    w.shown = w.ok([...PLAN, "--web", ...extra]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["run"]);
    write(join(w.base, "note.md"), "note");
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    return w;
  };

  it("adds the Space to it, gives the published address, and sends and stops nothing", () => {
    const w = planned(["--web-at", `${AT}/`]);
    expect(w.shown).toMatch(/capy-web {4}uses the one this container already runs/);
    expect(w.shown).toContain(`opened at ${AT}`);
    expect(w.shown).not.toMatch(/not encrypted/);
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toContain(`${AT}/#token=fedcba9876543210`);
    expect(out).not.toMatch(/ssh -N/);
    expect(existsSync(join(w.remote, ".local/share/capy-delegate"))).toBe(false);
    expect(JSON.parse(JSON.parse(read(spaceOf(w))).json).tabs[0].tree.state.run).toContain("claude --resume");
    w.fails(["web", "--stop"], /belongs to its container/);
    w.ok(["back"], { answer: "yes" });
    expect(alive(w.pid)).toBe(true);
    expect(existsSync(spaceOf(w))).toBe(false);
  });

  it("falls back to a tunnel, says when it ends, and takes the address later", () => {
    const w = planned();
    const out = w.ok(["handoff", "--finish"], { answer: "" });
    expect(out).toMatch(/-L 2\d{4}:127\.0\.0\.1:7474 -- server/);
    expect(out).toMatch(/stops working when this machine is off/);
    expect(w.ok(["web", "--web-at", AT], { answer: "" })).toContain(`${AT}/#token=`);
    expect(w.ok(["web", "--web-at", AT])).toMatch(/capy-delegate web --web-at http:\/\/100\.75\.1\.2:7474\n$/);
    expect(w.output).not.toMatch(/token/);
    const here = w.ok(["web", "--web-at", "http://127.0.0.1:7474"], { answer: "" });
    expect(here).toMatch(/only works on the machine that runs the container/);
    expect(here).not.toMatch(/when this machine is off/);
    w.ok(["web", "--web-at", "http://192.168.1.5:7474"], { answer: "" });
    expect(w.errors).toMatch(/not encrypted/);
  });

  it("moves the work and says how to retry while it is still installing", () => {
    const w = planned([], { running: false });
    w.ok(["handoff", "--finish"], { answer: "" });
    expect(w.errors).toMatch(/The work did move.*is not running: it may still be installing/s);
    expect(stateOf(w).phase).toBe("remote");
  });

  it("only takes an address for that container, and nothing else in it", () => {
    const w = world();
    withClaude(w);
    w.fails([...PLAN, "--web-at", AT], /--web-at is for a container/);
    webService(w, { running: false });
    for (const bad of ["100.75.1.2:7474", "ftp://a", `${AT}/x`, `${AT}/#token=a`, "http://u:p@a"]) w.fails([...PLAN, "--web-at", bad], /--web-at must be only/);
    expect(w.ok([...PLAN, "--web-at", "http://192.168.1.5:7474"])).toMatch(/192\.168\.1\.5:7474 is not encrypted/);
    // Asking for a copy of its own is still possible.
    expect(w.ok([...PLAN, "--web-from", webBundle(w)])).toMatch(/copies capy-web/);
  });

  it("knows which addresses are already encrypted or never leave this machine", () => {
    const clear = (a) => planLib.clearText(planLib.cleanWebAddress(a));
    expect(["http://127.0.0.1:1", "http://localhost", "http://100.64.0.1", "http://pi.tail1.ts.net:7474", "http://[fd7a:115c:a1e0::1]:7474", "https://pi.example"].filter(clear)).toEqual([]);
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
