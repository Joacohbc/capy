// @vitest-environment node
// capy-move-to-machine: what a compromised destination sends back.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { delegated, picture, read, remoteLib, world, write } from "@/agents/move-skill.fixture.js";

describe("capy-move-to-machine: a hostile destination", () => {
  const tamper = (w, script) => write(w.env.FAKE_TAMPER, `cd "$1" && ${script}\n`);

  it.each([
    ["an option as the index", "sed -i 's#^index_tree=.*#index_tree=--index-output=VICTIM#' manifest"],
    ["an option as the files", "sed -i 's#^work_tree=.*#work_tree=--output=VICTIM#' manifest"],
    ["a second ref after the commit", "sed -i 's#^\\(work_commit=.*\\)#\\1 refs/heads/feat/x#' manifest"],
    ["a repeated value", "line=$(grep ^work_tree manifest) && echo \"$line\" >> manifest"],
    ["an unknown value", "echo extra=1 >> manifest"],
    ["another commit's files", "sed -i \"s#^work_tree=.*#work_tree=$(sed -n s/^index_tree=//p manifest)#\" manifest"],
    ["a replacement ref", "echo \"$(sed -n s/^head_oid=//p manifest) refs/replace/$(sed -n s/^head_oid=//p manifest)\" >> refs"],
    ["the stash as a ref", "echo \"$(sed -n s/^head_oid=//p manifest) refs/stash\" >> refs"],
    ["an option as a branch", "sed -i 's#^head_ref=.*#head_ref=--help#' manifest"],
    ["a branch name with a space", "sed -i 's#refs/heads/other$#refs/heads/other #' refs"],
    ["a branch name with a tab", "sed -i 's#refs/heads/other$#refs/heads/other\\t#' refs"],
    ["a branch name that climbs", "echo \"$(sed -n s/^head_oid=//p manifest) refs/heads/../x\" >> refs"],
    ["a stash that does not exist", "echo 1111111111111111111111111111111111111111 x >> stashes"],
    ["a commit that is not a stash", "echo \"$(sed -n s/^index_commit=//p manifest) x\" >> stashes"],
    ["an invalid stash", "echo '--help x' >> stashes"],
  ])("cannot send %s", (_, script) => {
    for (const changedHere of [false, true]) {
      const w = delegated();
      write(join(w.there, "new.txt"), "x\n");
      if (changedHere) write(join(w.root, "mine.txt"), "mine\n");
      const victim = join(w.local, "victim");
      write(victim, "precious\n");
      const before = [picture(w, w.root), w.git("for-each-ref")];
      tamper(w, script.replaceAll("VICTIM", victim));
      w.fails(["back"], /the other side sent/, { answer: "yes" });
      expect([picture(w, w.root), w.git("for-each-ref")]).toEqual(before);
      expect(read(victim)).toBe("precious\n");
    }
  });

  // Sends another commit with the same files, as the work that has not been committed.
  const otherCommit = (parent) => `h=$(sed -n s/^head_oid=//p manifest) && git init -q --bare b.git && echo "THERE/.git/objects" > b.git/objects/info/alternates && git --git-dir=b.git fetch -q ./bundle '+refs/*:refs/*' && n=$(git --git-dir=b.git commit-tree "$(sed -n s/^work_tree=//p manifest)" -p "$h" ${parent} -m other) && git --git-dir=b.git update-ref refs/capy-delegate/out/work "$n" && git --git-dir=b.git bundle create -q bundle --all && rm -rf b.git && sed -i "s#^work_commit=.*#work_commit=$n#" manifest`;

  it("cannot change a commit after the answer, nor add history to it", () => {
    const w = delegated();
    write(join(w.there, "new.txt"), "x\n");
    write(join(w.root, "mine.txt"), "mine\n");
    w.fails(["back"], /ask the user/);
    const code = w.errors.match(/--confirmed ([0-9a-f]{20})/)[1];
    const before = w.git("for-each-ref");
    tamper(w, otherCommit("").replace("THERE", w.there));
    w.fails(["back", "--confirmed", code], /not what would be done now/);
    const hidden = w.gitIn(w.there)("commit-tree", "HEAD^{tree}", "-m", "hidden").trim();
    tamper(w, otherCommit(`-p ${hidden}`).replace("THERE", w.there));
    w.fails(["back"], /data that does not match/, { answer: "yes" });
    expect(w.git("for-each-ref")).toBe(before);
  });

  it("cannot fill the disk with a file that grows when it is unpacked", () => {
    const w = world();
    const tar = (...args) => execFileSync("tar", ["-C", w.base, ...args]);
    write(join(w.base, "in/a b"), "x");
    tar("-cf", join(w.base, "good.tar"), "in");
    tar("-czf", join(w.base, "zip.tar"), "in");
    // A gzip with a stored name that puts the mark of a plain tar where it is looked for.
    const zip = readFileSync(join(w.base, "zip.tar"));
    const name = Buffer.from(`${"n".repeat(247)}ustar\0`);
    write(join(w.base, "disguised.tar"), Buffer.concat([zip.subarray(0, 3), Buffer.from([8]), zip.subarray(4, 10), name, zip.subarray(10)]));
    execFileSync("truncate", ["-s", "7T", join(w.base, "in/huge")]);
    tar("-Scf", join(w.base, "sparse.tar"), "in");
    remoteLib.unpack(w.env, join(w.base, "good.tar"), join(w.base, "good"));
    expect(read(join(w.base, "good/in/a b"))).toBe("x");
    expect(() => remoteLib.unpack(w.env, join(w.base, "zip.tar"), join(w.base, "zip"))).toThrow(/not a plain tar/);
    expect(readFileSync(join(w.base, "disguised.tar")).toString("latin1", 257, 262)).toBe("ustar");
    expect(() => remoteLib.unpack(w.env, join(w.base, "disguised.tar"), join(w.base, "disguised"))).toThrow(/compressed/i);
    expect(existsSync(join(w.base, "disguised/in"))).toBe(false);
    expect(() => remoteLib.unpack(w.env, join(w.base, "sparse.tar"), join(w.base, "sparse"))).toThrow(/does not fit/);
    expect(existsSync(join(w.base, "sparse/in"))).toBe(false);
  });

  it("cannot pass its error text for messages of this command", () => {
    const w = delegated();
    writeFileSync(join(w.there, ".git/config"), "[broken\n");
    w.fails(["back"], /./, { answer: "yes" });
    expect(w.errors.trim().split("\n").every((l, i) => l.startsWith(i ? "  server| " : "capy-move-to-machine: server| "))).toBe(true);
  });

  it("cannot write escape sequences on the terminal", () => {
    const w = delegated();
    writeFileSync(join(w.there, ".git/capy-delegate/id"), "\u001b]0;x\u0007\n");
    w.fails(["back"], /another move/, { answer: "yes" });
    expect(w.errors).not.toMatch(/[\u001b\u0007]/);
  });
});
