import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { fmtBytes, fmtUntil } from "@/plugins/kit.js";
import { setLang } from "@/lib/i18n.js";
import { createPollRouter, exposeTarget, MIN_WATCH_MS, needsModule, nonOverlapping, pluginMountKey, pollSlot, watchSpec, pluginPets, pluginSource, pluginStructures, pluginTargetHost, pluginTilesets, shellQuote } from "@/plugins/host.js";
import { DF_ARGV, MAX_DISKS, diskLabel, fullest, parseDf, pickDisks } from "@plugins/system-monitor/disks.js";
import { PS_FIELDS, PS_FORMAT, groupContainers, parseLabels, parseLines, parsePorts, parseSize } from "@plugins/docker-monitor/parse.js";

describe("expose target", () => {
  it("passes a valid local port and drops anything else", () => {
    expect(exposeTarget({ port: 5173, bind: "any", addr: "0.0.0.0", name: "node" })).toEqual({ port: 5173, bind: "any", addr: "0.0.0.0", name: "node" });
    expect(exposeTarget({ port: 3000 })).toEqual({ port: 3000, bind: null, addr: null, name: "" });
    expect(exposeTarget({ port: 3000, bind: "evil", addr: "x; rm", name: "n".repeat(100) })).toEqual({ port: 3000, bind: null, addr: null, name: "n".repeat(64) });
    for (const bad of [null, {}, { port: 0 }, { port: 70000 }, { port: "80" }, { port: 1.5 }]) expect(exposeTarget(bad)).toBe(null);
  });
});

describe("plugin kit", () => {
  it("formats bytes and countdowns", () => {
    expect([fmtBytes(0), fmtBytes(512), fmtBytes(1536), fmtBytes(7.8 * 1024 ** 3)]).toEqual(["0", "512B", "1.5K", "7.8G"]);
    const now = 0;
    expect([fmtUntil(35_000, now), fmtUntil(4 * 3600_000 + 20 * 60_000, now), fmtUntil(2 * 86400_000 + 17 * 3600_000, now)]).toEqual(["35s", "4h 20m", "2d 17h"]);
  });

  it("quotes argv so a shell runs it literally", () => {
    expect(shellQuote(["docker", "logs", "a b", "it's;rm -rf /"])).toBe("'docker' 'logs' 'a b' 'it'\\''s;rm -rf /'");
  });
});

describe("plugin watches (push)", () => {
  it("validates specs and enforces the minimum interval", () => {
    expect(watchSpec({ exec: ["docker", "ps"], every: 10 })).toEqual({ exec: ["docker", "ps"], every: MIN_WATCH_MS });
    expect(watchSpec({ system: "ports", every: 5000, wake: ["docker", "events"] })).toEqual({ system: "ports", every: 5000, wake: ["docker", "events"] });
    for (const bad of [{}, { exec: ["a"], system: "ports" }, { exec: "docker ps" }, { exec: [] }, { system: "disk" }, { exec: ["a"], wake: "x" }]) {
      expect(() => watchSpec(bad)).toThrow();
    }
  });

  it("routes pushed samples to the subscriber of that host and key", () => {
    const router = createPollRouter();
    const got = [];
    const off = router.on(pollSlot("rbpi", "docker-monitor", "ps"), (r) => got.push(["rbpi", r]));
    router.on(pollSlot(null, "docker-monitor", "ps"), (r) => got.push(["local", r]));
    router.dispatch({ host: "rbpi", key: "docker-monitor/ps", value: 1 });
    router.dispatch({ host: null, key: "docker-monitor/ps", error: "boom" });
    router.dispatch({ host: "other", key: "docker-monitor/ps", value: 3 });
    off();
    router.dispatch({ host: "rbpi", key: "docker-monitor/ps", value: 4 });
    expect(got).toEqual([["rbpi", { value: 1 }], ["local", { error: "boom" }]]);
  });
});

describe("plugin polling and hosts", () => {
  it("skips ticks while the previous run is still pending", async () => {
    let calls = 0;
    let release;
    const run = nonOverlapping(() => { calls++; return new Promise((r) => { release = r; }); });
    const first = run();
    expect(await run()).toBe(false);
    expect(await run()).toBe(false);
    release();
    expect(await first).toBe(true);
    const next = run();
    await new Promise((r) => setTimeout(r, 0));
    release();
    expect(await next).toBe(true);
    expect(calls).toBe(2);
  });

  it("keeps polling after a failed run", async () => {
    const errors = [];
    const run = nonOverlapping(() => { throw new Error("docker timeout"); }, (e) => errors.push(e.message));
    expect(await run()).toBe(true);
    expect(await run()).toBe(true);
    expect(errors).toEqual(["docker timeout", "docker timeout"]);
  });

  it("routes plugins to the active host unless the manifest pins them local", () => {
    const docker = { id: "docker-monitor" };
    const usage = { id: "ai-usage", runsOn: "local" };
    expect(pluginTargetHost(docker, "rbpi")).toBe("rbpi");
    expect(pluginTargetHost(docker, null)).toBeNull();
    expect(pluginTargetHost(usage, "rbpi")).toBeNull();
    expect(pluginSource(docker, "rbpi", false)).toBeNull();
    expect(pluginSource(docker, "rbpi", true)).toEqual({ host: "rbpi", remote: true });
    expect(pluginSource(usage, "rbpi", true)).toEqual({ host: null, remote: false });
  });

  it("remounts a section when its host changes or reconnects, never for local plugins", () => {
    const docker = { id: "docker-monitor" };
    const usage = { id: "ai-usage", runsOn: "local" };
    expect(pluginMountKey(docker, null, {})).toBe("local");
    expect(pluginMountKey(docker, "rbpi", { rbpi: "connecting" })).toBe("rbpi:down");
    expect(pluginMountKey(docker, "rbpi", { rbpi: "connected" })).toBe("rbpi:up");
    expect(pluginMountKey(usage, "rbpi", { rbpi: "connected" })).toBe("local");
  });

  it("built-in manifests declare where they run", () => {
    const runsOn = (id) => JSON.parse(readFileSync(join(import.meta.dirname, "../../../plugins", id, "plugin.json"), "utf8")).runsOn;
    expect(runsOn("ai-usage")).toBe("local");
    expect(runsOn("docker-monitor")).toBeUndefined();
  });
});

describe("docker parsing", () => {
  it("asks docker ps only for the parsed fields, never the slow .Size", () => {
    expect(PS_FORMAT).not.toMatch(/\.Size|\{\{json \.\}\}/);
    const line = PS_FORMAT.replace(/\{\{json \.(\w+)\}\}/g, (_, f) => JSON.stringify(`${f}-value`));
    expect(Object.keys(JSON.parse(line))).toEqual(PS_FIELDS);
    const [c] = groupContainers(parseLines(JSON.stringify({ Names: "a", Labels: "", State: "running", Image: "img", Status: "Up", Ports: "" })), []).flatMap((g) => g.containers);
    expect(c).toMatchObject({ name: "a", image: "img", state: "running", status: "Up" });
  });

  it("groups containers by compose project with stats", () => {
    const ps = parseLines([
      JSON.stringify({ Names: "capy-db", State: "running", Labels: "com.docker.compose.project=capy,x=y", Image: "postgres" }),
      JSON.stringify({ Names: "capy-old", State: "exited", Labels: "com.docker.compose.project=capy" }),
      JSON.stringify({ Names: "solo", State: "running", Labels: "" }),
      "not json",
    ].join("\n"));
    const stats = [{ Name: "capy-db", CPUPerc: "12.5%", MemUsage: "100MiB / 15GiB" }, { Name: "solo", CPUPerc: "1%", MemUsage: "1.5GiB / 15GiB" }];
    const groups = groupContainers(ps, stats);
    expect(groups.map((g) => [g.project, g.running, g.containers.length])).toEqual([["capy", 1, 2], ["sin proyecto", 1, 1]]);
    expect(groups[0].cpu).toBe(12.5);
    expect(groups[0].mem).toBe(100 * 1024 ** 2);
    expect(groups[0].containers[0].name).toBe("capy-db");
    expect(parseSize("2.2GB")).toBe(2.2e9);
    const perMachine = groupContainers(ps, stats, 4);
    expect(perMachine[0].cpu).toBe(12.5 / 4);
    expect(parsePorts("0.0.0.0:18080->8080/tcp, [::]:18080->8080/tcp, 5432/tcp")).toEqual(["18080→8080"]);
    expect(parseLabels("a=1,b=x=y")).toEqual({ a: "1", b: "x=y" });
  });
});

describe("system disks", () => {
  const DF = [
    "Filesystem     Type         1B-blocks         Used        Avail Mounted on",
    "efivarfs       efivarfs        262144       183044        73980 /sys/firmware/efi/efivars",
    "/dev/nvme0n1p5 ext4      242433744896 189908185088  40136060928 /",
    "/dev/nvme0n1p1 vfat         268435456    139059200    129376256 /boot/efi",
    "/dev/sda1      exfat    1000196800512 658098880512 342097920000 /media/user/My Disk",
    "/dev/nvme0n1p6 btrfs     100000000000  90000000000  10000000000 /home",
    "/dev/nvme0n1p6 btrfs     100000000000  90000000000  10000000000 /home/user/.snapshots",
    "/dev/loop3     squashfs      58720256     58720256            0 /snap/core/1",
    "/dev/vda1      ext4      100000000000  95000000000   5000000000 /etc/hosts",
    "garbage line",
  ].join("\n");

  it("asks df for bytes of local filesystems only", () => {
    expect(DF_ARGV.slice(0, 3)).toEqual(["df", "-B1", "-l"]);
    expect(DF_ARGV).toContain("--output=source,fstype,size,used,avail,target");
  });

  it("parses df rows, keeping mount points with spaces and computing use like df", () => {
    const rows = parseDf(DF);
    expect(rows).toHaveLength(8);
    const media = rows.find((r) => r.source === "/dev/sda1");
    expect(media.target).toBe("/media/user/My Disk");
    expect(media.share).toBeCloseTo(658098880512 / (658098880512 + 342097920000));
    expect(parseDf("")).toEqual([]);
    expect(parseDf(null)).toEqual([]);
  });

  it("keeps one meter per real device, root first, then the fullest", () => {
    const disks = pickDisks(parseDf(DF));
    expect(disks.map((d) => d.target)).toEqual(["/", "/home", "/media/user/My Disk"]);
    expect(fullest(disks).target).toBe("/home");
    expect(fullest([])).toBeNull();
    const many = Array.from({ length: 9 }, (_, i) => ({ source: `/dev/x${i}`, fstype: "ext4", size: 10, used: i, avail: 10 - i, target: `/mnt/${i}`, share: i / 10 }));
    expect(pickDisks(many)).toHaveLength(MAX_DISKS);
    expect(pickDisks(many)[0].target).toBe("/mnt/8");
  });

  it("labels mount points briefly", () => {
    expect(diskLabel("/")).toBe("/");
    expect(diskLabel("/home")).toBe("home");
    expect(diskLabel("/media/user/My Disk")).toBe("My Disk");
  });
});

describe("install.sh", () => {
  const ROOT = join(import.meta.dirname, "../../..");
  const optional = readFileSync(join(ROOT, "install.sh"), "utf8").match(/^OPTIONAL="([^"]*)"/m)[1];
  const listed = optional.split("\n").map((line) => line.split("|")[0]);

  it("lists every program a built-in plugin may exec as an optional dependency", () => {
    const programs = readdirSync(join(ROOT, "plugins")).flatMap((id) => {
      const manifest = JSON.parse(readFileSync(join(ROOT, "plugins", id, "plugin.json"), "utf8"));
      return (manifest.permissions ?? []).filter((p) => p.startsWith("exec:")).map((p) => p.slice(5));
    });
    expect(programs.length).toBeGreaterThan(0);
    expect(listed).toEqual(expect.arrayContaining(programs));
  });
});

describe("plugin pets", () => {
  const pet = { id: "capybara", sprite: "capybara.svg", frame: [32, 24], animations: { idle: { row: 0, frames: 2, fps: 2 } } };
  const info = (id, pets, sidebar = []) => ({ info: { id, contributes: { pets, sidebar } } });

  it("collects valid pets from every plugin and reports the invalid ones", () => {
    const errors = [];
    const kinds = pluginPets([info("pets", [pet, { ...pet, id: "bad", sprite: "../x.svg" }]), info("mine", [{ ...pet, id: "dragon" }])], (e) => errors.push(e));
    expect([...kinds.keys()]).toEqual(["pets/capybara", "mine/dragon"]);
    expect(errors).toHaveLength(1);
  });

  it("only imports code for plugins that contribute sidebar sections", () => {
    expect(needsModule(info("pets", [pet]).info)).toBe(false);
    expect(needsModule(info("x", [], [{ id: "a", title: "A" }]).info)).toBe(true);
  });

  it("ships a valid built-in capybara", () => {
    const manifest = JSON.parse(readFileSync(join(import.meta.dirname, "../../../plugins/pets/plugin.json"), "utf8"));
    expect([...pluginPets([{ info: manifest }]).keys()]).toContain("pets/capybara");
    const [meadow] = pluginTilesets([{ info: manifest }]);
    expect(meadow.tiles.find((t) => t.id === "grass")).toMatchObject({ solid: true, under: "pets/meadow/dirt" });
    expect(meadow.tiles.filter((t) => !t.solid).length).toBeGreaterThan(0);
    // Built-in structures only use built-in tiles.
    const kinds = new Set(meadow.tiles.map((t) => t.kind));
    const structures = pluginStructures([{ info: manifest }]);
    expect(structures.length).toBeGreaterThan(0);
    for (const s of structures) expect(s.tiles.every(([, , kind]) => kinds.has(kind))).toBe(true);
    // Every built-in pet kind is valid and none flies.
    const pets = pluginPets([{ info: manifest }]);
    const all = ["capybara", "cat-orange", "cat-black", "cat-cow", "dog", "fox", "rabbit", "duck", "frog", "snail"];
    expect([...pets.keys()]).toEqual(all.map((id) => `pets/${id}`));
    expect([...pets.values()].filter((p) => p.flies).map((p) => p.kind)).toEqual([]);
    expect([...pets.values()].filter((p) => p.swims).map((p) => p.kind)).toEqual(["pets/capybara", "pets/duck", "pets/frog"]);
    // All of them are live SVGs: every state has its own animated file.
    for (const p of pets.values()) expect(Object.values(p.animations).flat().every((v) => v.svg?.startsWith(`capy-plugin://pets/${p.kind.slice(5)}/`))).toBe(true);
    // Every pet has food it eats, and every food has a pet that eats it.
    const categories = new Set(meadow.tiles.filter((t) => t.food).map((t) => t.category));
    for (const p of pets.values()) expect(p.diet?.some((d) => categories.has(d))).toBe(true);
    for (const c of categories) expect([...pets.values()].some((p) => p.diet.includes(c))).toBe(true);
    expect(pets.get("pets/cat-black").diet).toEqual(expect.arrayContaining(["fish", "milk"]));
  });

  it("names built-in pets, tiles and structures in the UI language", () => {
    const manifest = JSON.parse(readFileSync(join(import.meta.dirname, "../../../plugins/pets/plugin.json"), "utf8"));
    for (const [lang, cat, house] of [["en", "Black cat", "Little house"], ["es", "Gato negro", "Casita"]]) {
      setLang(lang);
      expect(pluginPets([{ info: manifest }]).get("pets/cat-black").name).toBe(cat);
      expect(pluginStructures([{ info: manifest }]).find((s) => s.id === "pets/house").name).toBe(house);
    }
    setLang("es");
  });
});
