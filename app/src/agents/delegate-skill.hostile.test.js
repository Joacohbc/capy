// @vitest-environment node
// capy-delegate: what a compromised destination sends back.
import { writeFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { delegated, picture, read, write } from "@/agents/delegate-skill.fixture.js";

describe("capy-delegate: a hostile destination", () => {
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

  it("cannot pass its error text for messages of this command", () => {
    const w = delegated();
    writeFileSync(join(w.there, ".git/config"), "[broken\n");
    w.fails(["back"], /./, { answer: "yes" });
    expect(w.errors.trim().split("\n").slice(1).every((l) => l.startsWith("  server| "))).toBe(true);
  });

  it("cannot write escape sequences on the terminal", () => {
    const w = delegated();
    writeFileSync(join(w.there, ".git/capy-delegate/id"), "\u001b]0;x\u0007\n");
    w.fails(["back"], /another delegation/, { answer: "yes" });
    expect(w.errors).not.toMatch(/[\u001b\u0007]/);
  });
});
