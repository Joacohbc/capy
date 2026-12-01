import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { fmtBytes, fmtUntil } from "@/plugins/kit.js";
import { shellQuote } from "@/plugins/host.js";
import { groupContainers, parseLabels, parseLines, parsePorts, parseSize } from "@plugins/docker-monitor/parse.js";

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

describe("docker parsing", () => {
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
