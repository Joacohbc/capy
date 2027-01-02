// @vitest-environment node
// capy-move-to-machine: the git state, the conversation and the note on their way out.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { chmodSync, copyFileSync, existsSync, readFileSync, readdirSync, rmSync, statSync, symlinkSync, utimesSync } from "node:fs";
import { dirname, join } from "node:path";
import { describe, expect, it } from "vitest";
import { ID, PLAN, claudeFile, cleanups, delegated, mess, picture, read, withClaude, world, write } from "@/agents/move-skill.fixture.js";

describe("capy-move-to-machine: git state", () => {
  it("arrives identical and leaves the origin untouched", () => {
    const w = world();
    mess(w);
    withClaude(w);
    const before = picture(w, w.root);
    const objects = w.git("count-objects", "-v");
    w.ok([...PLAN, "--include", ".env"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(picture(w, w.there)).toEqual(before);
    expect(picture(w, w.root)).toEqual(before);
    expect(w.git("count-objects", "-v")).toBe(objects);
    expect(w.git("for-each-ref", "refs/capy-delegate")).toBe("");
    expect(read(join(w.there, ".env"))).toBe("SECRET=1\n");
    expect(statSync(join(w.there, ".env")).mode & 0o777).toBe(0o600);
    expect(existsSync(join(w.there, "ignored"))).toBe(false);
    expect(w.gitIn(w.there)("for-each-ref", "refs/capy-delegate/in")).toBe("");
  });

  it("works from a linked worktree and with a detached HEAD", () => {
    const w = world();
    w.git("worktree", "add", "-q", "--detach", join(w.local, "wt"));
    const root = join(w.local, "wt");
    write(join(root, "a.txt"), "worktree\n");
    withClaude(w, root);
    w.ok(PLAN, { cwd: root });
    w.ok(["approve"], { answer: "server", cwd: root });
    w.ok(["send"], { cwd: root });
    const there = w.gitIn(join(w.remote, "wt"));
    expect(there("rev-parse", "HEAD")).toBe(w.git("rev-parse", "HEAD"));
    expect(there("status", "--porcelain")).toBe(" M a.txt\n");
    expect(() => there("symbolic-ref", "-q", "HEAD")).toThrow();
  });

  it("sending again follows new changes and keeps what was different there", () => {
    const w = world();
    mess(w);
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    write(join(w.there, "made there"), "x\n");
    rmSync(join(w.root, "new dir"), { recursive: true });
    write(join(w.root, "a.txt"), "again\n");
    w.git("commit", "-qam", "more");
    expect(w.ok(["send"])).toMatch(/kept in refs\/capy-delegate\/backup/);
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
    const there = w.gitIn(w.there);
    const backup = there("for-each-ref", "--format=%(refname)", "refs/capy-delegate/backup").trim().split("\n").filter((r) => r.endsWith("/work")).pop();
    expect(there("show", `${backup}:made there`)).toBe("x\n");
  });

  it("looks at a clone without rewriting its index", () => {
    const w = world();
    withClaude(w);
    execFileSync("git", ["clone", "-q", w.root, w.there], { env: w.env });
    utimesSync(join(w.there, "a.txt"), 1, 1);
    const before = readFileSync(join(w.there, ".git/index"));
    w.ok(PLAN);
    expect(readFileSync(join(w.there, ".git/index")).equals(before)).toBe(true);
  });

  it("uses a clean clone of the same project and keeps its own branches", () => {
    const w = world();
    withClaude(w);
    execFileSync("git", ["clone", "-q", w.root, w.there], { env: w.env });
    const there = w.gitIn(w.there);
    there("commit", "-q", "--allow-empty", "-m", "only there");
    const old = there("rev-parse", "HEAD").trim();
    write(join(w.root, "a.txt"), "local\n");
    w.ok(PLAN);
    expect(w.output).toMatch(/existing clone/);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(there("rev-parse", "HEAD")).toBe(w.git("rev-parse", "HEAD"));
    expect(there("for-each-ref", "--format=%(objectname)", "refs/capy-delegate/backup")).toContain(old);
  });

  it("never overwrites a file git ignores on the destination", () => {
    const w = world();
    withClaude(w);
    execFileSync("git", ["clone", "-q", w.root, w.there], { env: w.env });
    write(join(w.there, ".env"), "SERVER=1\n");
    write(join(w.root, ".gitignore"), "ignored/\n");
    write(join(w.root, ".env"), "LOCAL=1\n");
    w.git("add", ".env", ".gitignore");
    w.git("commit", "-qm", "track env");
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.fails(["send"], /a file there is in the way/);
    expect(read(join(w.there, ".env"))).toBe("SERVER=1\n");
  });

  it.each([
    ["a merge in progress", (w) => { w.git("switch", "-qc", "m"); write(join(w.root, "a.txt"), "m\n"); w.git("commit", "-qam", "m"); w.git("switch", "-q", "main"); write(join(w.root, "a.txt"), "n\n"); w.git("commit", "-qam", "n"); spawnSync("git", ["-C", w.root, "merge", "m"], { env: w.env }); }, /merge, rebase or similar is in progress/],
    ["another git process", (w) => write(join(w.root, ".git/index.lock"), ""), /index\.lock/],
  ])("refuses %s", (_, arrange, message) => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    arrange(w);
    w.fails(["send"], message);
    expect(existsSync(join(w.there, ".git"))).toBe(false);
  });

  it("leaves nested repositories out and says so", () => {
    const w = world();
    withClaude(w);
    execFileSync("git", ["init", "-q", join(w.root, "nested")], { env: w.env });
    write(join(w.root, "nested/f"), "x");
    w.gitIn(join(w.root, "nested"))("add", "f");
    w.gitIn(join(w.root, "nested"))("commit", "-qm", "n");
    expect(w.ok(PLAN)).toMatch(/nested\/ is another repository and stays here/);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(existsSync(join(w.there, "nested"))).toBe(false);
  });

  it.each([
    ["https://user:token@example.invalid/r.git", "https://example.invalid/r.git"],
    ["https://user:p@ss@example.invalid/r.git", "https://example.invalid/r.git"],
    ["HTTPS://user:token@example.invalid/r.git", "HTTPS://example.invalid/r.git"],
    ["https://example.invalid/r.git?private_token=token", "https://example.invalid/r.git"],
    ["ssh://git@example.invalid/r.git", "ssh://git@example.invalid/r.git"],
    ["ssh://git:pw@example.invalid/r.git", "ssh://git@example.invalid/r.git"],
    ["git@example.invalid:r.git", "git@example.invalid:r.git"],
  ])("sends the remote address %s without its password", (url, expected) => {
    const w = world();
    withClaude(w);
    w.git("remote", "add", "origin", url);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(w.gitIn(w.there)("config", "remote.origin.url").trim()).toBe(expected);
  });

  it.each(["../out", "/etc/passwd", ".git/config", "sub/.GIT/x", "a.txt", "missing", "."])("rejects --include %s", (path) => {
    const w = world();
    withClaude(w);
    expect(w.run([...PLAN, "--include", path])).toBe(1);
  });

  it("rejects an included symbolic link", () => {
    const w = world();
    withClaude(w);
    symlinkSync("/etc/hostname", join(w.root, ".env"));
    w.fails([...PLAN, "--include", ".env"], /symbolic link/);
  });
});

describe("capy-move-to-machine: interruptions and odd settings", () => {
  const ready = (w, ...extra) => {
    withClaude(w);
    w.ok([...PLAN, ...extra]);
    w.ok(["approve"], { answer: "server" });
  };
  const handoff = (w) => {
    write(join(w.base, "n"), "note");
    w.ok(["handoff", "--note", join(w.base, "n")]);
  };

  it.each([
    ["before preparing", "FAKE_BREAK", "-- prepare"],
    ["after preparing", "FAKE_LOSE", "-- prepare"],
    ["before restoring", "FAKE_BREAK", "-- restore"],
    ["after restoring", "FAKE_LOSE", "-- restore"],
  ])("`send` can be repeated after a cut %s", (_, how, text) => {
    const w = world();
    mess(w);
    ready(w);
    write(w.env[how], text);
    w.fails(["send"], /could not connect/);
    rmSync(w.env[how]);
    w.ok(["send"]);
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
  });

  it("sends again after a branch was renamed to a name that collides", () => {
    const w = world();
    mess(w);
    ready(w);
    w.ok(["send"]);
    w.git("branch", "-m", "other", "other/part");
    w.git("branch", "-m", "feat/x", "feat");
    const old = w.gitIn(w.there)("rev-parse", "other").trim();
    w.ok(["send"]);
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
    expect(w.gitIn(w.there)("for-each-ref", "--format=%(objectname) %(refname)", "refs/capy-delegate/backup")).toMatch(new RegExp(`${old} .*/refs/heads/other\\n`));
  });

  it("works when git is set to show signatures", () => {
    const w = world();
    const tree = w.git("rev-parse", "HEAD^{tree}").trim();
    const commit = execFileSync("git", ["-C", w.root, "hash-object", "-t", "commit", "-w", "--stdin"], { env: w.env, encoding: "utf8", input: `tree ${tree}\nauthor t <t@t> 1 +0000\ncommitter t <t@t> 1 +0000\ngpgsig -----BEGIN SSH SIGNATURE-----\n x\n -----END SSH SIGNATURE-----\n\nsigned\n` }).trim();
    w.git("reset", "-q", "--soft", commit);
    w.git("config", "log.showSignature", "true");
    ready(w);
    w.ok(["send"]);
    expect(w.gitIn(w.there)("rev-parse", "HEAD").trim()).toBe(commit);
  });

  it("continues a destination folder left half made", () => {
    const w = world();
    ready(w);
    const dir = join(w.local, ".local/state/capy/delegate");
    const { key } = JSON.parse(read(join(dir, readdirSync(dir)[0], "state.json")));
    write(join(w.there, ".git/capy-delegate/project"), `${key}\n`);
    w.ok(["send"]);
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
  });

  it("finishes the hand-off when the last answer was lost and something changed here since", () => {
    const w = world();
    ready(w);
    w.ok(["send"]);
    handoff(w);
    write(w.env.FAKE_LOSE, "-- mark");
    w.fails(["handoff", "--finish"], /could not connect/);
    rmSync(w.env.FAKE_LOSE);
    write(join(w.root, "late.txt"), "late\n");
    w.ok(["handoff", "--finish"]);
    expect(read(join(w.there, "late.txt"))).toBe("late\n");
    w.ok(["back"], { answer: "yes" });
  });

  it("a command does not start while another one of the same move runs", () => {
    const w = world();
    ready(w);
    w.ok(["send"]);
    const dir = join(w.local, ".local/state/capy/delegate");
    const lock = join(dir, readdirSync(dir)[0], "lock");
    write(lock, String(process.pid));
    for (const args of [["run"], ["send"], PLAN]) w.fails(args, /another command of this move is running/);
    rmSync(lock);
    w.ok(["run"]);
  });

  it("sends an approved ignored file again only when it changed here", () => {
    const w = world();
    write(join(w.root, ".env"), "ONE=1\n");
    ready(w, "--include", ".env");
    w.ok(["send"]);
    write(join(w.there, ".env"), "ADAPTED=1\n");
    w.ok(["send"]);
    expect(read(join(w.there, ".env"))).toBe("ADAPTED=1\n");
    handoff(w);
    write(join(w.root, ".env"), "TWO=1\n");
    w.ok(["handoff", "--finish"]);
    expect(read(join(w.there, ".env"))).toBe("TWO=1\n");
  });

  it("keeps an approved file ignored there when only this user's settings ignore it", () => {
    const w = world();
    write(join(w.root, ".git/info/exclude"), "local*\n");
    write(join(w.root, "local [1]!.secret"), "s\n");
    ready(w, "--include", "local [1]!.secret");
    w.ok(["send"]);
    expect(read(join(w.there, "local [1]!.secret"))).toBe("s\n");
    expect(w.gitIn(w.there)("status", "--porcelain")).toBe("");
  });

  it("closes the permissions of an approved file that was already there", () => {
    const w = world();
    write(join(w.root, ".env"), "ONE=1\n");
    withClaude(w);
    execFileSync("git", ["clone", "-q", w.root, w.there], { env: w.env });
    write(join(w.there, ".env"), "ONE=1\n", 0o644);
    w.ok([...PLAN, "--include", ".env"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(statSync(join(w.there, ".env")).mode & 0o777).toBe(0o600);
  });

  it("does not send an address used as the remote of a branch", () => {
    const w = world();
    w.git("config", "branch.main.remote", "https://user:token@example.invalid/r.git");
    w.git("config", "branch.main.merge", "refs/heads/main");
    ready(w);
    w.ok(["send"]);
    expect(read(join(w.there, ".git/config"))).not.toContain("token");
  });
});

describe("capy-move-to-machine: hand-off", () => {
  it("moves the conversation, its companions and the note, and says how to resume", () => {
    const w = delegated();
    const moved = claudeFile(w.remote, w.there);
    expect(read(moved)).toBe('{"n":1}\n');
    expect(read(join(dirname(moved), ID, "subagents/s1.jsonl"))).toBe("sub\n");
    expect(read(join(w.there, ".git/capy-delegate/note.md"))).toBe("Two tests are left.\n");
    expect(w.output).toContain(`claude --resume ${ID} 'This work moved`);
    w.fails(["send"], /the work is on the destination/);
    w.fails(PLAN, /already on another machine/);
  });

  it("sends the changes made after the last send", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    write(join(w.base, "n"), "note");
    w.ok(["handoff", "--note", join(w.base, "n")]);
    write(join(w.root, "late.txt"), "late\n");
    w.ok(["handoff", "--finish"]);
    expect(read(join(w.there, "late.txt"))).toBe("late\n");
  });

  it("waits until the agent is closed", async () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    write(join(w.base, "n"), "note");
    w.ok(["handoff", "--note", join(w.base, "n")]);
    copyFileSync(execFileSync("sh", ["-c", "command -v sleep"], { encoding: "utf8" }).trim(), join(w.base, "claude"));
    chmodSync(join(w.base, "claude"), 0o755);
    const agent = spawn(join(w.base, "claude"), ["60"], { cwd: w.root, stdio: "ignore" });
    cleanups.push(() => agent.kill());
    await new Promise((done) => agent.once("spawn", done));
    w.fails(["handoff", "--finish"], new RegExp(`still running .*pid ${agent.pid}`));
    w.ok(["handoff", "--finish", "--agent-closed"]);
  });

  it("does not replace a conversation that went on by itself on the other side", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    write(join(w.base, "n"), "note");
    w.ok(["handoff", "--note", join(w.base, "n")]);
    write(claudeFile(w.remote, w.there), "someone else's\n");
    w.fails(["handoff", "--finish"], /also changed on this side/);
    expect(read(claudeFile(w.remote, w.there))).toBe("someone else's\n");
  });
});
