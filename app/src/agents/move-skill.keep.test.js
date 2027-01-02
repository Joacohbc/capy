// @vitest-environment node
// capy-move-to-machine: nothing of the user's is lost on the way back.
import { spawnSync } from "node:child_process";
import { existsSync, readdirSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SCRIPTS, delegated, picture, read, world, write } from "@/agents/move-skill.fixture.js";

describe("capy-move-to-machine: coming back without losing anything", () => {
  const commitThere = (w, name, text) => {
    write(join(w.there, name), text);
    w.gitIn(w.there)("add", name);
    w.gitIn(w.there)("commit", "-qm", name);
  };
  const finish = (w) => w.ok(["back"], { answer: "yes" });
  const id = (w) => w.output.match(/delegate\/([0-9a-f]+)/)[1];

  it("a repeated `back` brings what was done there since the first attempt", () => {
    const w = delegated();
    commitThere(w, "one.txt", "1\n");
    write(w.env.FAKE_BREAK, " returned");
    w.fails(["back"], /could not connect/, { answer: "yes" });
    rmSync(w.env.FAKE_BREAK);
    commitThere(w, "two.txt", "2\n");
    finish(w);
    expect(read(join(w.root, "two.txt"))).toBe("2\n");
    expect(picture(w, w.root)).toEqual(picture(w, w.there));
  });

  it("the same when the work comes as branches", () => {
    const w = delegated();
    write(join(w.root, "mine.txt"), "mine\n");
    commitThere(w, "one.txt", "1\n");
    write(w.env.FAKE_BREAK, " returned");
    w.fails(["back"], /could not connect/, { answer: "yes" });
    rmSync(w.env.FAKE_BREAK);
    commitThere(w, "two.txt", "2\n");
    finish(w);
    expect(w.git("show", `delegate/${id(w)}-2:two.txt`)).toBe("2\n");
    expect(read(join(w.root, "mine.txt"))).toBe("mine\n");
  });

  it("repeats the branches when only their answer was lost", () => {
    const w = delegated();
    write(join(w.root, "mine.txt"), "mine\n");
    write(join(w.there, "pending.txt"), "x\n");
    const dir = join(w.local, ".local/state/capy/delegate");
    const file = join(dir, readdirSync(dir)[0], "state.json");
    const before = read(file);
    finish(w);
    writeFileSync(file, before);
    finish(w);
    expect(w.git("show", `delegate/${id(w)}:pending.txt`)).toBe("x\n");
  });

  it.each([
    ["got a commit", (w) => w.git("branch", "-f", "other", "HEAD")],
    ["was deleted", (w) => w.git("branch", "-D", "other")],
  ])("does not touch the files when the branch in use there %s here", (_, arrange) => {
    const w = delegated();
    w.gitIn(w.there)("stash", "-qu");
    w.gitIn(w.there)("switch", "-q", "other");
    arrange(w);
    const mine = picture(w, w.root);
    finish(w);
    const now = picture(w, w.root);
    expect([now.status, now.head, now.staged]).toEqual([mine.status, mine.head, mine.staged]);
    expect(w.git("rev-parse", `delegate/${id(w)}`)).toBe(w.gitIn(w.there)("rev-parse", "other"));
  });

  it("does not touch the files when a branch there took a name that collides", () => {
    const w = delegated();
    w.gitIn(w.there)("branch", "-m", "other", "other/part");
    const mine = picture(w, w.root);
    finish(w);
    expect(picture(w, w.root).status).toBe(mine.status);
    expect(w.git("rev-parse", `delegate/${id(w)}-other/part`)).toBe(w.git("rev-parse", "other"));
    expect(w.git("for-each-ref", "refs/capy-delegate/in")).toBe("");
  });

  it("brings the tags, new and moved", () => {
    const w = delegated();
    w.gitIn(w.there)("tag", "v2");
    w.gitIn(w.there)("tag", "-f", "v1");
    finish(w);
    expect(picture(w, w.root).refs).toBe(picture(w, w.there).refs);
  });

  it("brings the tags without moving the user's when this copy changed", () => {
    const w = delegated();
    write(join(w.root, "mine.txt"), "mine\n");
    const v1 = w.git("rev-parse", "v1");
    w.gitIn(w.there)("tag", "v2");
    w.gitIn(w.there)("tag", "-f", "v1");
    finish(w);
    expect(w.output).toMatch(/tag v2/);
    expect(w.git("rev-parse", "v1")).toBe(v1);
    expect(w.git("rev-parse", `refs/tags/delegate/${id(w)}-v1`, "v2")).toBe(w.gitIn(w.there)("rev-parse", "v1", "v2"));
  });

  it("keeps what was staged there and differs from the files", () => {
    const w = delegated();
    write(join(w.root, "mine.txt"), "mine\n");
    write(join(w.there, "s.txt"), "staged\n");
    w.gitIn(w.there)("add", "s.txt");
    write(join(w.there, "s.txt"), "later\n");
    finish(w);
    expect(w.git("show", `delegate/${id(w)}-staged-changes:s.txt`)).toBe("staged\n");
    expect(w.git("show", `delegate/${id(w)}:s.txt`)).toBe("later\n");
  });

  it("says which new files are gone because they are ignored there now", () => {
    const w = delegated(undefined, (x) => write(join(x.root, "local.conf"), "mine\n"));
    write(join(w.there, ".gitignore"), "ignored/\n.env\nlocal.conf\n");
    expect(finish(w)).toMatch(/kept in that backup:\n {2}local\.conf/);
  });

  it("only brings ignored files with --include", () => {
    const w = delegated();
    write(join(w.root, "a.txt"), "mine\n");
    w.fails(["back", "--include", "a.txt"], /not ignored by git/, { answer: "yes" });
    expect(read(join(w.root, "a.txt"))).toBe("mine\n");
  });

  it("does not move files outside the repository through a link that came back", () => {
    const w = delegated(undefined, (x) => {
      write(join(x.root, ".gitignore"), "ignored/\n.env\n*.secret\n");
      x.git("commit", "-qam", "ignore");
    });
    write(join(w.local, "outside/x.secret"), "mine\n");
    symlinkSync(join(w.local, "outside"), join(w.there, "conf"));
    w.gitIn(w.there)("add", "conf");
    w.gitIn(w.there)("commit", "-qm", "link");
    write(join(w.there, "conf/x.secret"), "theirs\n");
    write(join(w.local, "outside/x.secret"), "mine\n");
    w.run(["back", "--include", "conf/x.secret"], { answer: "yes" });
    expect(read(join(w.local, "outside/x.secret"))).toBe("mine\n");
  });

  it("refuses to place a file through a folder that is a link", () => {
    const w = world();
    write(join(w.local, "outside/x"), "mine\n");
    symlinkSync(join(w.local, "outside"), join(w.root, "conf"));
    symlinkSync(".git", join(w.root, "meta"));
    symlinkSync("src", join(w.root, "inside"));
    write(join(w.root, "src/x"), "mine\n");
    for (const file of ["conf/x", "conf/deep/x", "meta/x", "inside/x", "sub/.git/hooks/x"]) {
      const pack = join(w.base, "pack", file.replaceAll("/", "-"));
      write(join(pack, file), "theirs\n");
      const out = spawnSync("sh", ["-s", "--", "place", w.root, pack, join(w.base, "kept")], { input: read(join(SCRIPTS, "repo.sh")), env: w.env, encoding: "utf8" });
      expect(`${out.status} ${out.stderr}`, file).toMatch(/^[12] .*(is a link|belongs to git)/);
    }
    expect(read(join(w.local, "outside/x"))).toBe("mine\n");
    expect(existsSync(join(w.base, "kept"))).toBe(false);
  });

  it("keeps the marks of files hidden from git", () => {
    const w = delegated(undefined, (x) => {
      x.git("update-index", "--skip-worktree", "a.txt");
      write(join(x.root, "a.txt"), "hidden edit\n");
    });
    expect(read(join(w.there, "a.txt"))).toBe("hidden edit\n");
    finish(w);
    expect(w.git("ls-files", "-v", "a.txt")).toBe("S a.txt\n");
    expect(read(join(w.root, "a.txt"))).toBe("hidden edit\n");
  });

  it.each(["--skip-worktree", "--assume-unchanged"])("shows that a file hidden with %s was deleted there", (mark) => {
    const w = delegated(undefined, (x) => x.git("update-index", mark, "a.txt"));
    rmSync(join(w.there, "a.txt"));
    finish(w);
    expect(w.git("status", "--porcelain")).toBe(" D a.txt\n");
  });

  it("brings an ignored folder that does not exist here", () => {
    const w = delegated();
    rmSync(join(w.root, "ignored"), { recursive: true });
    write(join(w.there, "ignored/result"), "r\n");
    w.ok(["back", "--include", "ignored/"], { answer: "yes" });
    expect(read(join(w.root, "ignored/result"))).toBe("r\n");
  });

  it("brings a file ignored only there when there is none here, and never over one", () => {
    const w = delegated();
    write(join(w.there, ".gitignore"), "ignored/\n.env\nnew.conf\n");
    write(join(w.there, "new.conf"), "theirs\n");
    write(join(w.root, "new.conf"), "mine\n");
    w.fails(["back", "--include", "new.conf"], /rename yours first/, { answer: "yes" });
    expect(read(join(w.root, "new.conf"))).toBe("mine\n");
    rmSync(join(w.root, "new.conf"));
    w.ok(["back", "--include", "new.conf"], { answer: "yes" });
    expect(read(join(w.root, "new.conf"))).toBe("theirs\n");
  });

  it("does not bring the agents' credentials inside an included folder", () => {
    const w = delegated();
    write(join(w.there, "ignored/.credentials.json"), "{}");
    w.fails(["back", "--include", "ignored"], /never travels/, { answer: "yes" });
    expect(existsSync(join(w.root, "ignored/.credentials.json"))).toBe(false);
  });
});
