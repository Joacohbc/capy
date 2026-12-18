import { describe, expect, it } from "vitest";
import { accessOptions, cloudflareSetup, effectiveMode, tunnelMessage, validHostname, validTunnelName } from "@/lib/web-access.js";

const TS = { running: true, dnsName: "pc.tail1234.ts.net", ipv4: "100.101.102.103", https: true };
const CF = { loggedIn: true, tunnels: ["capy"] };
const byId = (opts) => Object.fromEntries(opts.map((o) => [o.id, o]));

describe("web access options", () => {
  it("offers local only while detecting or when nothing is installed", () => {
    for (const detect of [null, { tailscale: null, cloudflared: null }]) {
      const opts = byId(accessOptions(detect));
      expect(opts.local.available).toBe(true);
      for (const id of ["tailscale", "tailscale-ip", "cloudflare"]) {
        expect(opts[id].available).toBe(false);
        expect(opts[id].reason).toBeTruthy();
      }
    }
  });

  it("offers both Tailscale modes when it is connected", () => {
    const opts = byId(accessOptions({ tailscale: TS, cloudflared: null }));
    expect(opts.tailscale.available && opts["tailscale-ip"].available).toBe(true);
    const stopped = byId(accessOptions({ tailscale: { ...TS, running: false }, cloudflared: null }));
    expect(stopped.tailscale.available || stopped["tailscale-ip"].available).toBe(false);
    const noIp = byId(accessOptions({ tailscale: { ...TS, ipv4: null }, cloudflared: null }));
    expect([noIp.tailscale.available, noIp["tailscale-ip"].available]).toEqual([true, false]);
  });

  it("offers Cloudflare whenever cloudflared is installed, so its guide can be shown", () => {
    expect(byId(accessOptions({ tailscale: null, cloudflared: { loggedIn: false, tunnels: [] } })).cloudflare.available).toBe(true);
  });

  it("falls back to local when the saved mode is not available", () => {
    const opts = accessOptions({ tailscale: null, cloudflared: CF });
    expect(effectiveMode("cloudflare", opts)).toBe("cloudflare");
    expect(effectiveMode("tailscale", opts)).toBe("local");
    expect(effectiveMode(null, opts)).toBe("local");
    expect(effectiveMode("bogus", opts)).toBe("local");
  });
});

describe("names typed for Cloudflare", () => {
  it("mirror capy_core::tunnel validation", () => {
    expect(validHostname("capy.example.com")).toBe(true);
    for (const bad of ["", "capy", "https://capy.example.com", "capy.example.com/x", "capy.example.com:443", "a..b", "-a.com", "Capy.example.com", "10.0.0.1"]) {
      expect(validHostname(bad), bad).toBe(false);
    }
    expect(validTunnelName("capy")).toBe(true);
    for (const bad of ["", "-h", "a b", "a/b", ".x", "a".repeat(65)]) expect(validTunnelName(bad), bad).toBe(false);
  });
});

describe("cloudflare setup guide", () => {
  it("uses the configured names and marks what is already done", () => {
    const steps = cloudflareSetup(CF, "capy", "capy.example.com");
    expect(steps.map((s) => s.cmd).filter(Boolean)).toEqual([
      "cloudflared tunnel login",
      "cloudflared tunnel create capy",
      "cloudflared tunnel route dns capy capy.example.com",
    ]);
    expect(steps.map((s) => s.done)).toEqual([true, true, false, false]);
    expect(steps[3].link).toMatch(/^https:\/\/one\.dash\.cloudflare\.com/);
  });

  it("never puts an invalid name in a command", () => {
    const steps = cloudflareSetup({ loggedIn: false, tunnels: [] }, "-x; rm", "evil host");
    expect(steps[1].cmd).toBe("cloudflared tunnel create capy");
    expect(steps[2].cmd).toBe("cloudflared tunnel route dns capy capy.example.com");
    expect(steps[0].done).toBe(false);
  });
});

describe("tunnel messages", () => {
  it("explains every state that is not ready", () => {
    const ctx = { tunnel: "capy", hostname: "capy.example.com" };
    expect(tunnelMessage({ state: "needsEnable", url: "https://login.tailscale.com/f/serve?node=n1" }, ctx).link).toBe("https://login.tailscale.com/f/serve?node=n1");
    expect(tunnelMessage({ state: "needsOperator" }, ctx).cmd).toBe("sudo tailscale set --operator=$USER");
    expect(tunnelMessage({ state: "needsLogin" }, ctx).cmd).toBe("cloudflared tunnel login");
    expect(tunnelMessage({ state: "notFound" }, ctx).cmd).toBe("cloudflared tunnel create capy");
    expect(tunnelMessage({ state: "notRouted" }, ctx).cmd).toBe("cloudflared tunnel route dns capy capy.example.com");
    expect(tunnelMessage({ state: "unreachable" }, ctx).text).toContain("capy.example.com");
    expect(tunnelMessage({ state: "unprotected" }, ctx).text).toContain("capy.example.com");
    expect(tunnelMessage({ state: "ready", url: "x" }, ctx)).toBe(null);
  });

  it("only links to Tailscale's own site", () => {
    expect(tunnelMessage({ state: "needsEnable", url: "https://evil.example.com/" }, {}).link).toBe(null);
  });
});
