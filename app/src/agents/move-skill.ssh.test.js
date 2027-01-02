// @vitest-environment node
// capy-move-to-machine over a real SSH server.
import { execFileSync, spawn, spawnSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readdirSync, statSync } from "node:fs";
import { userInfo } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { PLAN, cleanups, mess, picture, remoteLib, withClaude, world, write } from "@/agents/move-skill.fixture.js";

const SSHD = "/usr/sbin/sshd";
describe.skipIf(!existsSync(SSHD))("capy-move-to-machine over a real SSH server", () => {
  it("goes and comes back", async () => {
    const w = world({ project: "delegate project" });
    mess(w);
    withClaude(w);
    const keys = join(w.base, "keys");
    mkdirSync(keys, { mode: 0o700 });
    for (const k of ["host", "user"]) execFileSync("ssh-keygen", ["-q", "-t", "ed25519", "-N", "", "-f", join(keys, k)]);
    copyFileSync(join(keys, "user.pub"), join(keys, "authorized"));
    const port = 20000 + (process.pid % 20000);
    write(join(keys, "enter"), `#!/bin/sh\ncd "${w.remote}" && exec env -i HOME="${w.remote}" PATH=/usr/bin:/bin SHELL=/bin/sh sh -c "$SSH_ORIGINAL_COMMAND"\n`, 0o755);
    write(join(keys, "sshd"), `Port ${port}\nListenAddress 127.0.0.1\nHostKey ${keys}/host\nAuthorizedKeysFile ${keys}/authorized\nStrictModes no\nPasswordAuthentication no\nPidFile none\nForceCommand ${keys}/enter\n`);
    write(join(keys, "config"), `Host server\n  HostName 127.0.0.1\n  Port ${port}\n  User ${userInfo().username}\n  IdentityFile ${keys}/user\n  IdentitiesOnly yes\n  StrictHostKeyChecking no\n  UserKnownHostsFile /dev/null\n  LogLevel ERROR\n`);
    write(join(w.base, "bin/ssh"), `#!/bin/sh\nexec /usr/bin/ssh -F "${keys}/config" "$@"\n`, 0o755);
    const server = spawn(SSHD, ["-D", "-e", "-f", join(keys, "sshd")], { stdio: "ignore" });
    cleanups.push(() => server.kill());
    // The runtime folder turns on the shared connection.
    w.env.XDG_RUNTIME_DIR = join(w.base, "run");
    mkdirSync(w.env.XDG_RUNTIME_DIR, { mode: 0o700 });
    cleanups.unshift(() => spawnSync(join(w.base, "bin/ssh"), ["-O", "exit", "-o", `ControlPath=${w.env.XDG_RUNTIME_DIR}/capy-delegate-%C`, "server"], { env: w.env }));
    const up = () => spawnSync(join(w.base, "bin/ssh"), ["server", "true"], { env: w.env }).status === 0;
    for (let i = 0; i < 50 && !up(); i++) await new Promise((r) => setTimeout(r, 100));

    w.ok([...PLAN, "--include", ".env", "--verify", "test -f a.txt"]);
    w.ok(["approve"], { answer: "server" });
    w.ok(["send"]);
    expect(readdirSync(w.env.XDG_RUNTIME_DIR)).toHaveLength(1);
    // The limit of a download holds also when another process writes it, the one of the shared connection.
    write(join(w.remote, "big"), "x".repeat(300_000));
    const there = remoteLib.machine(w.env, "server");
    expect(() => there.get("big", join(w.base, "got"), 1000)).toThrow(/server sent more than/);
    expect(statSync(join(w.base, "got")).size).toBe(1001);
    there.get("big", join(w.base, "got"), 300_000);
    expect(() => there.get("missing", join(w.base, "got"))).toThrow(/No such file/);
    w.ok(["run"]);
    expect(picture(w, w.there)).toEqual(picture(w, w.root));
    write(join(w.base, "n"), "note");
    w.ok(["handoff", "--note", join(w.base, "n")]);
    w.ok(["handoff", "--finish"]);
    write(join(w.there, "there.txt"), "x\n");
    w.ok(["back"], { answer: "yes" });
    expect(picture(w, w.root)).toEqual(picture(w, w.there));
  });
});
