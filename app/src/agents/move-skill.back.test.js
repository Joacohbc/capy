// @vitest-environment node
// capy-move-to-machine: the way back, and every agent there and back.
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, existsSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ID, PLAN, SCRIPTS, claudeFile, cleanups, delegated, picture, planLib, read, world, write } from "@/agents/move-skill.fixture.js";

describe("capy-move-to-machine: coming back", () => {
  const work = (w) => {
    const there = w.gitIn(w.there);
    there("add", "-A");
    there("commit", "-qm", "done there");
    there("branch", "made-there");
    write(join(w.there, "pending.txt"), "half\n");
    write(join(w.there, ".git/capy-delegate/return-note.md"), "Login works.\n");
    writeFileSync(claudeFile(w.remote, w.there), '{"n":1}\n{"n":2}\n');
  };

  it("updates an untouched copy to match the destination, keeping what it replaces", () => {
    const w = delegated();
    const old = picture(w, w.root);
    write(join(w.there, "a.txt"), "stashed there\n");
    w.gitIn(w.there)("stash", "push", "-qm", "new there");
    work(w);
    w.fails(["back"], /ask the user, and only after they say yes/);
    expect(w.output).toMatch(/Bring back server/);
    expect(w.output).toMatch(/stash from there: On [^\n]*: new there\n/);
    expect(w.output).not.toMatch(/second stash/);
    expect(w.output).toMatch(/Also the note left there \(13 B\)/);
    const code = w.errors.match(/--confirmed ([0-9a-f]{20})/)[1];
    write(join(w.there, "later.txt"), "after the question\n");
    w.fails(["back", "--confirmed", code], /not what would be done now.*--confirmed/s);
    expect(picture(w, w.root)).toEqual(old);
    w.ok(["back", "--confirmed", w.errors.match(/--confirmed ([0-9a-f]{20})/)[1]]);
    expect(picture(w, w.root)).toEqual(picture(w, w.there));
    expect(read(join(w.root, ".env"))).toBe("SECRET=1\n");
    expect(read(claudeFile(w.local, w.root))).toBe('{"n":1}\n{"n":2}\n');
    expect(read(join(w.root, ".git/capy-delegate/return-note.md"))).toBe("Login works.\n");
    const backup = w.git("for-each-ref", "--format=%(refname)", "refs/capy-delegate/backup").trim().split("\n").find((r) => r.endsWith("/work"));
    expect(w.git("show", `${backup}:a.txt`)).toContain("NINE");
    expect(w.ok(["status"])).toMatch(/returned/);
  });

  it("does nothing if this copy changes while the question is open", () => {
    const w = delegated();
    work(w);
    const answer = () => {
      write(join(w.root, "a.txt"), "typed while reading\n");
      return "yes";
    };
    w.fails(["back"], /changed while waiting/, { answer });
    expect(read(join(w.root, "a.txt"))).toBe("typed while reading\n");
    expect(w.ok(["back"], { answer: "yes" })).toMatch(/This copy changed since it was sent/);
  });

  it("finds the agent's folder although the user finishes in a terminal without its settings", () => {
    const w = world();
    const config = join(w.local, ".claude2");
    const file = join(config, "projects/x", `${ID}.jsonl`);
    write(file, "one\n");
    write(join(w.base, "note.md"), "note");
    w.ok(PLAN, { extra: { CLAUDE_CONFIG_DIR: config } });
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    expect(w.ok(["handoff", "--finish"])).not.toContain("CLAUDE_CONFIG_DIR");
    writeFileSync(claudeFile(w.remote, w.there), "one\ntwo\n");
    expect(w.ok(["back"], { answer: "yes" })).toContain(`CLAUDE_CONFIG_DIR=${config} claude --resume`);
    expect(read(file)).toBe("one\ntwo\n");
  });

  it("never touches a copy that changed: the work comes in its own branch", () => {
    const w = delegated();
    work(w);
    write(join(w.root, "mine.txt"), "mine\n");
    const mine = picture(w, w.root);
    w.ok(["back"], { answer: "yes" });
    const now = picture(w, w.root);
    expect({ ...now, refs: null }).toEqual({ ...mine, refs: null });
    const id = w.output.match(/delegate\/([0-9a-f]+)/)[1];
    expect(w.git("show", `delegate/${id}:pending.txt`)).toBe("half\n");
    expect(w.git("rev-parse", `delegate/${id}^`)).toBe(w.gitIn(w.there)("rev-parse", "HEAD"));
    expect(w.git("rev-parse", `delegate/${id}-made-there`)).toBe(w.gitIn(w.there)("rev-parse", "made-there"));
  });

  it("treats rewritten history as a change on both sides", () => {
    const w = delegated();
    w.gitIn(w.there)("commit", "-q", "--amend", "-m", "rewritten");
    const before = w.git("rev-parse", "HEAD");
    expect(w.ok(["back"], { answer: "yes" })).toMatch(/were rewritten/);
    expect(w.git("rev-parse", "HEAD")).toBe(before);
  });

  it("keeps both conversations when it went on here too", () => {
    const w = delegated();
    work(w);
    writeFileSync(claudeFile(w.local, w.root), '{"n":1}\n{"other":1}\n');
    w.fails(["back"], /also changed on this side/, { answer: "yes" });
    expect(read(claudeFile(w.local, w.root))).toContain("other");
    w.ok(["back", "--skip-conversation"], { answer: "yes" });
    expect(read(claudeFile(w.local, w.root))).toContain("other");
  });

  it("can be repeated after the connection drops half way", () => {
    const w = delegated();
    work(w);
    write(w.env.FAKE_BREAK, "conversation.tar");
    w.fails(["back"], /could not connect/, { answer: "yes" });
    expect(picture(w, w.root)).not.toEqual(picture(w, w.there));
    write(w.env.FAKE_BREAK, " returned");
    w.fails(["back"], /could not connect/, { answer: "yes" });
    rmSync(w.env.FAKE_BREAK);
    expect(w.ok(["back"], { answer: "yes" })).toMatch(/already here from an earlier attempt/);
    expect(picture(w, w.root)).toEqual(picture(w, w.there));
    expect(w.git("branch", "--list", "delegate/*")).toBe("");
    expect(read(claudeFile(w.local, w.root))).toContain('"n":2');
  });

  it("brings only the ignored files that were asked for", () => {
    const w = delegated();
    write(join(w.there, ".env"), "THERE=1\n");
    write(join(w.there, "ignored/other"), "x");
    w.ok(["back", "--include", ".env"], { answer: "yes" });
    expect(read(join(w.root, ".env"))).toBe("THERE=1\n");
    expect(existsSync(join(w.root, "ignored/other"))).toBe(false);
    const kept = execFileSync("find", [join(w.local, ".local/state/capy/delegate"), "-name", ".env"], { encoding: "utf8" }).trim();
    expect(read(kept)).toBe("SECRET=1\n");
  });

  it("refuses a link sent back in place of a file", () => {
    const w = delegated();
    symlinkSync("/etc/hostname", join(w.there, ".env"));
    w.fails(["back", "--include", ".env"], /unexpected file/, { answer: "yes" });
    expect(read(join(w.root, ".env"))).toBe("SECRET=1\n");
  });

  it("goes and comes back a second time", () => {
    const w = delegated();
    work(w);
    w.ok(["back"], { answer: "yes" });
    writeFileSync(claudeFile(w.local, w.root), '{"n":1}\n{"n":2}\n{"n":3}\n');
    write(join(w.root, "round2"), "2\n");
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    w.ok(["handoff", "--finish"]);
    expect(read(claudeFile(w.remote, w.there))).toContain('"n":3');
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
    expect(existsSync(join(w.there, ".git/capy-delegate/return-note.md"))).toBe(false);
    w.ok(["back"], { answer: "yes" });
  });
});

describe("capy-move-to-machine: the other agents, there and back", () => {
  const trip = (w, agent, id, change) => {
    write(join(w.base, "note.md"), "note");
    w.ok(["plan", "server", "--agent", agent, "--conversation", id, "--task", "x", "--dir", w.there]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    const out = w.ok(["handoff", "--finish"]);
    change();
    w.ok(["back"], { answer: "yes" });
    return out;
  };

  it("Codex", () => {
    const w = world();
    const file = `.codex/sessions/2026/01/02/rollout-2026-01-02T03-04-05-${ID}.jsonl`;
    write(join(w.local, file), "one\n");
    expect(trip(w, "codex", ID, () => writeFileSync(join(w.remote, file), "one\ntwo\n"))).toContain(`codex resume ${ID} '`);
    expect(read(join(w.local, file))).toBe("one\ntwo\n");
  });

  it("opencode, which ignores an import over a session it already has", () => {
    const w = world();
    const file = ".fake-opencode/ses_abc.json";
    write(join(w.local, file), '{"id":"ses_abc","n":1}\n');
    expect(trip(w, "opencode", "ses_abc", () => writeFileSync(join(w.remote, file), '{"id":"ses_abc","n":2}\n'))).toContain("opencode --session ses_abc --prompt '");
    expect(read(join(w.local, file))).toContain('"n":2');
  });

  it("opencode, when the answer of the import is lost", () => {
    const w = world();
    write(join(w.local, ".fake-opencode/ses_abc.json"), '{"id":"ses_abc","n":1}\n');
    write(join(w.base, "note.md"), "note");
    w.ok(["plan", "server", "--agent", "opencode", "--conversation", "ses_abc", "--task", "x"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    write(w.env.FAKE_LOSE, "-- install opencode");
    w.fails(["handoff", "--finish"], /could not connect/);
    rmSync(w.env.FAKE_LOSE);
    w.ok(["handoff", "--finish"]);
  });

  it("Antigravity stops when the conversation went on only in the write-ahead log", () => {
    const w = world();
    const data = join(w.local, ".gemini/antigravity-cli/conversations");
    const agent = (home, ...args) => spawnSync("sh", ["-s", "--", ...args], { input: read(join(SCRIPTS, "agent.sh")), env: { HOME: home, PATH: "/usr/bin:/bin" }, encoding: "utf8" });
    write(join(data, `${ID}.db`), "db1");
    const packed = agent(w.local, "pack", "agy", ID, join(w.base, "p"), "/");
    const sum = packed.stdout.match(/sum=(\w+)/)[1];
    write(join(data, `${ID}.db-wal`), "went on here");
    write(join(w.base, "p/main"), "db2");
    const placed = agent(w.local, "install", "agy", ID, join(w.base, "p"), `conversations/${ID}.db`, sum, join(w.base, "d/b"), "/");
    expect(placed.stderr).toMatch(/also changed on this side/);
    expect(read(join(data, `${ID}.db`))).toBe("db1");
  });

  it("Antigravity, there and back with the whole command", () => {
    const w = world();
    // Two machines here cannot have the same path, which is what this agent needs.
    planLib.AGENTS.agy.samePath = false;
    cleanups.push(() => (planLib.AGENTS.agy.samePath = true));
    const file = `.gemini/antigravity-cli/conversations/${ID}.db`;
    write(join(w.local, file), "db1");
    write(join(w.local, `${file}-wal`), "wal1");
    const out = trip(w, "agy", ID, () => {
      expect([read(join(w.remote, file)), read(join(w.remote, `${file}-wal`))]).toEqual(["db1", "wal1"]);
      write(join(w.remote, `${file}-wal`), "wal2");
    });
    expect(out).toContain(`agy --conversation ${ID} -i '`);
    expect([read(join(w.local, file)), read(join(w.local, `${file}-wal`))]).toEqual(["db1", "wal2"]);
  });

  it.each([
    ["the conversation", (w) => writeFileSync(claudeFile(w.remote, w.there), '{"n":1}\n{"n":"later"}\n')],
    ["its subagents", (w) => write(claudeFile(w.remote, w.there).replace(".jsonl", "/subagents/s1.jsonl"), "later\n")],
    ["an included file", (w) => write(join(w.there, ".env"), "SECRET=later\n")],
    ["the return note", (w) => write(join(w.there, ".git/capy-delegate/return-note.md"), "later\n")],
  ])("an earlier yes does not serve if %s changed there", (_, change) => {
    const w = delegated();
    write(join(w.there, ".env"), "SECRET=2\n");
    const args = ["back", "--include", ".env"];
    const codeOf = () => w.errors.match(/--confirmed ([0-9a-f]{20})/)[1];
    w.fails(args, /ask the user/);
    const code = codeOf();
    change(w);
    w.fails([...args, "--confirmed", code], /not what would be done now/);
    expect(read(join(w.root, ".env"))).toBe("SECRET=1\n");
    expect(read(claudeFile(w.local, w.root))).toBe('{"n":1}\n');
    const later = codeOf();
    chmodSync(join(w.there, ".env"), 0o755);
    w.fails([...args, "--confirmed", later], /not what would be done now/);
    w.ok([...args, "--confirmed", codeOf()]);
  });

  it("without a conversation there is no agent to close: the agent asks and runs it", () => {
    const w = world();
    write(join(w.base, "note.md"), "note");
    w.ok(["plan", "server", "--agent", "claude", "--note-only", "--task", "x"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(w.ok(["handoff", "--note", join(w.base, "note.md")])).toMatch(/Ask the user whether .*after they say yes, run/);
    w.ok(["handoff", "--finish"]);
  });

  it("opencode asks again before running among files that already came back", () => {
    const w = world();
    const file = ".fake-opencode/ses_abc.json";
    write(join(w.local, file), '{"id":"ses_abc","n":1}\n');
    write(join(w.base, "note.md"), "note");
    w.ok(["plan", "server", "--agent", "opencode", "--conversation", "ses_abc", "--task", "x"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["handoff", "--note", join(w.base, "note.md")]);
    w.ok(["handoff", "--finish"]);
    write(join(w.there, "opencode.json"), "{}\n");
    write(w.env.FAKE_BREAK, " returned");
    w.fails(["back"], /could not connect/, { answer: "yes" });
    rmSync(w.env.FAKE_BREAK);
    writeFileSync(join(w.remote, file), '{"id":"ses_abc","n":3}\n');
    w.fails(["back"], /not accepted/, { answer: "yes" });
    expect(read(join(w.local, file))).not.toContain('"n":3');
    w.fails(["back"], /ask the user/);
    expect(w.output).toMatch(/review them first, above all opencode\.json/);
    const code = w.errors.match(/--confirmed ([0-9a-f]{20})/)[1];
    writeFileSync(join(w.remote, file), '{"id":"ses_abc","n":3,"later":1}\n');
    w.fails(["back", "--confirmed", code], /not what would be done now/);
    expect(read(join(w.local, file))).not.toContain('"n":3');
    w.ok(["back"], { answer: "import" });
    expect(read(join(w.local, file))).toContain('"n":3');
  });

  it("opencode, when the import was killed before it could be written down", () => {
    const w = world();
    const agent = (...args) => spawnSync("sh", ["-s", "--", ...args], { input: read(join(SCRIPTS, "agent.sh")), env: { HOME: w.local, PATH: "/usr/bin:/bin" }, encoding: "utf8" });
    write(join(w.base, "in/main"), '{"id":"ses_abc","n":1}\n');
    const install = () => agent("install", "opencode", "ses_abc", join(w.base, "in"), "ses_abc", "-", join(w.base, "d/b"), w.root);
    expect(install().status).toBe(0);
    rmSync(join(w.base, "d/installed"));
    expect(install().stderr).toMatch(/also changed on this side/);
    write(join(w.base, "d/importing"), "");
    expect(install().status).toBe(0);
  });

  it("Antigravity, with its files and only when it is idle", () => {
    const w = world();
    const data = ".gemini/antigravity-cli";
    write(join(w.local, data, `conversations/${ID}.db`), "db1");
    write(join(w.local, data, `conversations/${ID}.db-wal`), "wal1");
    write(join(w.local, data, `brain/${ID}/scratch/s.txt`), "s");
    write(join(w.local, ".agy-list"), `${ID}  1 KB  now  active  t\n`);
    const agent = (home, ...args) => spawnSync("sh", ["-s", "--", ...args], { input: read(join(SCRIPTS, "agent.sh")), env: { HOME: home, PATH: "/usr/bin:/bin" }, encoding: "utf8" });
    const busy = agent(w.local, "pack", "agy", ID, join(w.base, "p"), "/");
    expect(busy.stderr).toMatch(/still has the conversation/);
    write(join(w.local, ".agy-list"), `${ID}  1 KB  now  idle  t\n`);
    expect(agent(w.local, "pack", "agy", ID, join(w.base, "p"), "/").status).toBe(0);
    const placed = agent(w.remote, "install", "agy", ID, join(w.base, "p"), `conversations/${ID}.db`, "-", join(w.base, "b"), "/x");
    expect(`${placed.status} ${placed.stderr}`).toBe("0 ");
    expect(read(join(w.remote, data, `conversations/${ID}.db`))).toBe("db1");
    expect(read(join(w.remote, data, `conversations/${ID}.db-wal`))).toBe("wal1");
    expect(read(join(w.remote, data, `brain/${ID}/scratch/s.txt`))).toBe("s");
  });
});
