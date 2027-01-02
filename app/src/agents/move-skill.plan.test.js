// @vitest-environment node
// capy-move-to-machine: what stops a move, the approval and the pure decisions.
import { execFileSync } from "node:child_process";
import { existsSync, mkdirSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { ID, PLAN, planLib, read, returnPlan, separateRefs, withClaude, world, write } from "@/agents/move-skill.fixture.js";

describe("capy-move-to-machine: destination checks", () => {
  it.each([
    ["the agent is missing", { remoteAgents: ["codex"] }, () => {}, /Claude Code \(claude\) is not installed on the destination/],
    ["nobody signed in", {}, (w) => rmSync(join(w.remote, ".signed-in")), /not signed in on the destination: run there "claude auth login"/],
    ["the agent is older", {}, (w) => write(join(w.remote, ".agent-version"), "2.0.9"), /older on the destination \(2\.0\.9\)/],
    ["the folder has other content", {}, (w) => write(join(w.there, "x"), "x"), /the folder has other content/],
    ["the folder is another repository", {}, (w) => { mkdirSync(w.there, { recursive: true }); w.gitIn(w.there)("init", "-q"); }, /it is another repository/],
    ["the host does not answer", {}, (w) => write(w.env.FAKE_DOWN, ""), /could not connect to server/],
  ])("stops before writing anything there when %s", (_, options, arrange, message) => {
    const w = world(options);
    withClaude(w);
    arrange(w);
    const before = execFileSync("find", [w.remote], { encoding: "utf8" });
    w.fails(PLAN, message);
    expect(execFileSync("find", [w.remote], { encoding: "utf8" })).toBe(before);
    expect(existsSync(join(w.local, ".local/state/capy/delegate"))).toBe(false);
  });

  it("knows opencode is not signed in although its command succeeds", () => {
    const w = world();
    write(join(w.local, ".fake-opencode/ses_abc.json"), '{"id":"ses_abc"}');
    const args = ["plan", "server", "--agent", "opencode", "--conversation", "ses_abc", "--task", "x"];
    w.ok(args);
    rmSync(join(w.remote, ".signed-in"));
    w.fails(args, /opencode is not signed in/);
    expect(w.ok([...args, "--skip-login-check"])).toMatch(/sign-in NOT verified/);
  });

  it("needs the same path for Antigravity, unless the conversation stays", () => {
    const w = world();
    write(join(w.local, `.gemini/antigravity-cli/conversations/${ID}.db`), "db");
    const args = ["plan", "server", "--agent", "agy", "--conversation", ID, "--task", "x"];
    w.fails(args, /keeps working in the folder where the conversation started/);
    w.ok(["plan", "server", "--agent", "agy", "--note-only", "--task", "x"]);
  });

  it("detects the agent and its conversation from the environment", () => {
    const w = world();
    withClaude(w);
    const out = JSON.parse(w.ok(["check", "server", "--json"], { extra: { CLAUDE_CODE_SESSION_ID: ID } }));
    expect([out.agent, out.conversation, out.dir]).toEqual(["claude", ID, w.there]);
  });

  it("finds a conversation kept under CLAUDE_CONFIG_DIR", () => {
    const w = world();
    withClaude(w);
    execFileSync("mv", [join(w.local, ".claude"), join(w.local, ".claude2")]);
    w.fails(PLAN, /was not found on this machine/);
    w.ok(PLAN, { extra: { CLAUDE_CONFIG_DIR: join(w.local, ".claude2") } });
  });

  it.each(["-oProxyCommand=x", "a b", "host;id", "$(id)", "user@-x", ""])("rejects the host %j", (host) => {
    const w = world();
    expect(w.run(["check", "--", host])).not.toBe(0);
    expect(w.run(["check", host])).not.toBe(0);
    expect(existsSync(w.env.FAKE_LOG)).toBe(false);
  });
});

describe("capy-move-to-machine: what would travel by surprise", () => {
  const approved = (w, ...extra) => {
    w.ok([...PLAN, ...extra]);
    w.ok(["approve"], { answer: "server" });
  };

  it("stops at a secret that appeared after the approval", () => {
    const w = world();
    withClaude(w);
    approved(w);
    write(join(w.root, "id_rsa"), "key");
    w.fails(["send"], /look like secrets and are not in the approved plan: id_rsa/);
    expect(existsSync(w.there)).toBe(false);
    w.ok(PLAN);
    expect(w.output).toMatch(/id_rsa \(NOT ignored/);
  });

  it("never sends the agents' credentials", () => {
    const w = world();
    withClaude(w);
    write(join(w.root, ".claude/.credentials.json"), "{}");
    w.fails(PLAN, /credentials\.json holds an agent's credentials/);
    write(join(w.root, ".gitignore"), ".claude/\n");
    w.fails([...PLAN, "--include", ".claude"], /never travels/);
    w.ok(PLAN);
  });

  it("warns about ignored files inside a stash", () => {
    const w = world();
    withClaude(w);
    write(join(w.root, ".env"), "SECRET=1\n");
    w.git("stash", "-qa");
    expect(w.ok(PLAN)).toMatch(/\.env in the stash [0-9a-f]{10} \(ignored by git/);
  });

  it("does not run Docker before the approval", () => {
    const w = world();
    withClaude(w);
    write(join(w.base, "bin/docker"), '#!/bin/sh\ntouch "$HOME/docker-ran"\n', 0o755);
    write(join(w.root, "compose.yaml"), "services: {}\n");
    expect(w.ok(PLAN)).toMatch(/images and volumes of compose\.yaml stay here/);
    expect(existsSync(join(w.local, "docker-ran"))).toBe(false);
  });

  it("notices secrets that are staged, in the plan and after it", () => {
    const w = world();
    withClaude(w);
    write(join(w.root, "server.pem"), "key");
    w.git("add", "server.pem");
    approved(w);
    expect(w.ok(["status"])).toMatch(/approved/);
    write(join(w.root, "id_rsa"), "key");
    w.git("add", "id_rsa");
    w.fails(["send"], /not in the approved plan: id_rsa;/);
  });

  it("notices ignored files stashed after the approval", () => {
    const w = world();
    withClaude(w);
    approved(w);
    write(join(w.root, ".env"), "SECRET=1\n");
    w.git("stash", "-qa");
    w.fails(["send"], /not in the approved plan: \.env in the stash/);
  });

  it("a command with line breaks cannot forge a row of the plan", () => {
    const w = world();
    withClaude(w);
    expect(w.ok([...PLAN, "--setup", "true\nVerify      nothing"])).toContain("true\\nVerify");
  });

  it("treats a full disk as no space, and an older agent as a stop even without the conversation", () => {
    const side = { os: "Linux", arch: "x", missingTools: [], agent: "/a", agent_version: "2.0.0", signed_in: true, capyd: "1", free_kb: 0, writable: true };
    const ask = (remote) => planLib.assess({ agent: "claude", local: { ...side, agent_version: "2.1.0" }, remote, target: "absent", dir: "/x", root: "/x", needBytes: 10, conversation: null }).blockers.join();
    expect(ask(side)).toMatch(/not enough free space/);
    expect(ask(side)).toMatch(/is older/);
    expect(ask({ ...side, free_kb: null })).not.toMatch(/free space/);
  });
});

describe("capy-move-to-machine: approval", () => {
  it("does nothing without the user's approval", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    for (const args of [["send"], ["run"], ["handoff", "--finish"], ["back"]]) w.fails(args, /has not approved this plan/);
    w.fails(["approve"], /This copies the project.*ask the user, and only after they say yes/s);
    w.fails(["approve", "--confirmed", "0123456789"], /not what would be done now/);
    w.fails(["approve"], /not accepted/, { answer: "yes" });
    w.fails(["send"], /has not approved/);
    expect(existsSync(w.there)).toBe(false);
  });

  it("takes the user's yes from the conversation, for that plan only", () => {
    const w = world();
    withClaude(w);
    const codeOf = (text) => text.match(/approve \w+ --confirmed ([0-9a-f]{20})/)[1];
    const first = codeOf(w.ok(PLAN));
    const second = codeOf(w.ok(PLAN));
    w.fails(["approve", "--confirmed", first], /not what would be done now/);
    w.fails(["send"], /has not approved/);
    w.ok(["approve", "--confirmed", second]);
    w.ok(["send"]);
  });

  it("a plan edited after the approval is not approved", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    const dir = join(w.local, ".local/state/capy/delegate");
    const file = join(dir, readdirSync(dir)[0], "state.json");
    const state = JSON.parse(read(file));
    state.plan.include = [".env"];
    writeFileSync(file, JSON.stringify(state));
    w.fails(["send"], /has not approved/);
  });

  it("runs only the plan's commands unless the plan allows others", () => {
    const w = world();
    withClaude(w);
    w.ok(PLAN);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.fails(["run", "--", "touch", "extra"], /does not allow other commands/);
    w.ok([...PLAN, "--allow-run"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    w.ok(["run", "--", "touch", "it's here"]);
    expect(existsSync(join(w.there, "it's here"))).toBe(true);
  });

  it("does not hand off while the verification fails", () => {
    const w = world();
    withClaude(w);
    w.ok([...PLAN, "--setup", "echo ready > ignored-by-nobody", "--verify", "false"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(w.run(["run"])).toBe(1);
    write(join(w.base, "n"), "note");
    w.fails(["handoff", "--note", join(w.base, "n")], /not verified/);
    w.ok(["handoff", "--note", join(w.base, "n"), "--unverified"]);
  });

  it("shows control characters of file names and tasks as plain text", () => {
    const w = world();
    withClaude(w);
    const out = w.ok([...PLAN.slice(0, -1), "a\u001b[2Jb\u202ec"]);
    expect(out).toContain("a?[2Jb?c");
  });
});

describe("capy-move-to-machine: pure decisions", () => {
  it("replaces only an untouched copy", () => {
    const sent = { head_ref: "refs/heads/main", head_oid: "1", index_tree: "i", work_tree: "w" };
    const base = { sent, sentRefs: "1 refs/heads/main\n", nowState: sent, nowRefs: "1 refs/heads/main\n", remoteRefs: "2 refs/heads/main\n", rewritten: new Set(), head: { ref: "refs/heads/main", oid: "2" } };
    expect(returnPlan(base)).toMatchObject({ replace: true, update: [["2", "refs/heads/main", true]] });
    expect(returnPlan({ ...base, nowState: { ...sent, work_tree: "x" } })).toMatchObject({ replace: false, touched: ["work_tree"] });
    expect(returnPlan({ ...base, nowRefs: "3 refs/heads/main\n" }).replace).toBe(false);
    expect(returnPlan({ ...base, rewritten: new Set(["refs/heads/main"]) }).replace).toBe(false);
    // A branch only touched here is not a conflict.
    expect(returnPlan({ ...base, sentRefs: "1 refs/heads/main\n1 refs/heads/b\n", nowRefs: "1 refs/heads/main\n5 refs/heads/b\n", remoteRefs: "2 refs/heads/main\n1 refs/heads/b\n" }).conflicts).toEqual([]);
    // Internal refs are never brought.
    expect(returnPlan({ ...base, remoteRefs: "2 refs/heads/main\n2 refs/stash\n2 refs/replace/1\n" }).update).toHaveLength(1);
    expect(separateRefs({ update: [["2", "refs/heads/main", true], ["3", "refs/tags/n", false], ["4", "refs/tags/o", true]], conflicts: [["5", "refs/heads/b"]] }, "refs/heads/main", "id")).toBe("5 refs/heads/delegate/id-b\n3 refs/tags/n\n4 refs/tags/delegate/id-o\n");
  });

  it("quotes for a remote shell, compares versions and recognizes secrets", () => {
    const words = ["a b", "it's", "$(id)", "`x`", "", "ñ", "-n", "a\nb"];
    expect(execFileSync("sh", ["-c", `printf '%s\\0' ${planLib.commandLine(words)}`], { encoding: "utf8" }).split("\0").slice(0, -1)).toEqual(words);
    expect(planLib.compareVersions("2.1.10", "2.1.9")).toBeGreaterThan(0);
    expect(planLib.compareVersions("", "2.1.9")).toBe(null);
    expect([".env", "x/.env.local", "id_rsa", "a.pem", ".env.example", "env.js", "keys.js"].filter(planLib.looksSecret)).toEqual([".env", "x/.env.local", "id_rsa", "a.pem"]);
  });

  it("every agent the skill names is one capy can resume, with a valid id only", async () => {
    const { resumeArgv } = await import("@/agents/recovery.js");
    for (const [name, spec] of Object.entries(planLib.AGENTS)) expect(spec.resume(ID, "p").slice(0, 3), name).toEqual(resumeArgv(name, ID));
    for (const id of ["-x", "a/b", "", "a b", "../x"]) expect(() => planLib.cleanConversation(id)).toThrow();
  });
});
