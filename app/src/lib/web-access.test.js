import { describe, expect, it } from "vitest";
import { INSTALL_CLOUDFLARED, QUICK_TUNNEL_LIMITS, devSubdomain, devTailscaleUrl, loopbackTarget, quickTunnelRequest, INSTALL_TAILSCALE, MAX_ALLOWED_MAIL, accessOptions, cloudflareFlavor, cloudflareSetup, effectiveMode, isSavedTunnel, joinHostname, splitHostname, validSubdomain, parseAllowedMail, publicMailWildcards, tunnelMessage, validAllowedMail, validHostname, validTunnelName } from "@/lib/web-access.js";
import * as webAccess from "@/lib/web-access.js";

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

  it("links to the install page of what is missing, only once detection says so", () => {
    const none = byId(accessOptions({ tailscale: null, cloudflared: null }));
    expect([none.tailscale.install, none["tailscale-ip"].install, none.cloudflare.install]).toEqual([INSTALL_TAILSCALE, INSTALL_TAILSCALE, INSTALL_CLOUDFLARED]);
    const detecting = byId(accessOptions(null));
    expect(detecting.tailscale.install || detecting.cloudflare.install).toBeFalsy();
    const installed = byId(accessOptions({ tailscale: { ...TS, running: false }, cloudflared: CF }));
    expect(installed.tailscale.install || installed.cloudflare.install).toBeFalsy();
    for (const url of [INSTALL_TAILSCALE, INSTALL_CLOUDFLARED]) expect(url).toMatch(/^https:\/\//);
  });

  it("uses a named tunnel with a Cloudflare login, else a protected quick tunnel", () => {
    expect(cloudflareFlavor(CF)).toBe("named");
    expect(cloudflareFlavor({ loggedIn: false, tunnels: [], quickProtect: true })).toBe("quick");
    expect(cloudflareFlavor({ loggedIn: false, tunnels: [], quickProtect: false })).toBe("update");
    expect(cloudflareFlavor(null)).toBe(null);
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

describe("emails a quick tunnel lets in", () => {
  it("mirror capy_core::tunnel::parse_allowed_mail", () => {
    expect(parseAllowedMail("Alice@Example.com, *@example.org")).toEqual(["alice@example.com", "*@example.org"]);
    expect(parseAllowedMail("a@x.io b@y.io\n")).toEqual(["a@x.io", "b@y.io"]);
    for (const bad of ["", " , ", "alice", "@example.com", "alice@", "alice@localhost", "-x@example.com", "a b@x", "*.x@example.com", "a@example.com,--url=http://x", "**@example.com", null]) {
      expect(validAllowedMail(bad), String(bad)).toBe(false);
    }
    expect(publicMailWildcards("alice@gmail.com, *@Gmail.com, *@example.org")).toEqual(["*@gmail.com"]);
    expect(publicMailWildcards("bad")).toEqual([]);
    const many = Array.from({ length: MAX_ALLOWED_MAIL + 1 }, (_, i) => `u${i}@example.com`).join(",");
    expect(parseAllowedMail(many)).toBe(null);
  });
});

describe("cloudflare setup guide", () => {
  it("asks only for the login in a terminal; capy does the tunnel and the DNS", () => {
    const steps = cloudflareSetup(CF, "capy.example.com");
    expect(steps.map((s) => s.cmd).filter(Boolean)).toEqual(["cloudflared tunnel login"]);
    expect(steps.map((s) => s.done)).toEqual([true, false, false]);
    expect(steps[2].link).toMatch(/^https:\/\/one\.dash\.cloudflare\.com/);
    expect(steps[2].text).toContain("capy.example.com");
  });

  it("never puts an invalid hostname in the text", () => {
    const steps = cloudflareSetup({ loggedIn: false, tunnels: [] }, "evil host");
    expect(steps[2].text).toContain("capy.example.com");
    expect(steps[0].done).toBe(false);
  });
});

describe("exposed dev ports", () => {
  it("reach the Tailscale IP only when the server listens there", () => {
    expect(devTailscaleUrl({ port: 5173, bind: "any" }, "100.64.0.7")).toBe("http://100.64.0.7:5173");
    expect(devTailscaleUrl({ port: 5173, bind: "ip", addr: "100.64.0.7" }, "100.64.0.7")).toBe("http://100.64.0.7:5173");
    expect(devTailscaleUrl({ port: 5173, bind: "ip", addr: "192.168.1.4" }, "100.64.0.7")).toBe(null);
    expect(devTailscaleUrl({ port: 5173, bind: "local" }, "100.64.0.7")).toBe(null);
    expect(devTailscaleUrl({ port: 5173, bind: "any" }, null)).toBe(null);
    expect(devTailscaleUrl(null, "100.64.0.7")).toBe(null);
  });

  it("forward to the loopback the server listens on, or refuse", () => {
    expect(loopbackTarget({ bind: "local", addr: "127.0.0.1" })).toEqual({ v6: false });
    expect(loopbackTarget({ bind: "local", addr: "::1" })).toEqual({ v6: true });
    expect(loopbackTarget({ bind: "any", addr: "::" })).toEqual({ v6: false });
    expect(loopbackTarget({ bind: "local", addr: "127.0.0.2" })).toBe(null);
    expect(loopbackTarget({ bind: "ip", addr: "192.168.1.4" })).toBe(null);
  });

  it("propose dev-<port> as the subdomain, also when splitting over the zones", () => {
    expect(splitHostname(null, ["example.net"], devSubdomain(5173))).toEqual({ sub: "dev-5173", zone: "example.net" });
    expect(devSubdomain(5173)).toBe("dev-5173");
    expect(validSubdomain(devSubdomain(65535))).toBe(true);
  });
});

describe("quick tunnel request", () => {
  it("restricts to the emails, or is public (token only) when there are none", () => {
    expect(quickTunnelRequest(" alice@example.com ")).toEqual({ allowedMail: "alice@example.com", allowOpen: false });
    expect(quickTunnelRequest("")).toEqual({ allowedMail: null, allowOpen: true });
    expect(quickTunnelRequest("   ")).toEqual({ allowedMail: null, allowOpen: true });
    expect(quickTunnelRequest(null)).toEqual({ allowedMail: null, allowOpen: true });
    expect(quickTunnelRequest("alice")).toBe(null);
  });
});

describe("quick tunnel limits", () => {
  it("lists the session cap, the changing URL and the request cap", () => {
    const limits = QUICK_TUNNEL_LIMITS();
    expect(limits.length).toBeGreaterThanOrEqual(5);
    expect(limits.some((l) => l.includes("4 horas"))).toBe(true);
    expect(limits[0]).toContain("pocos segundos");
    expect(limits.some((l) => l.includes("200"))).toBe(true);
  });
});

describe("hostname under a zone", () => {
  const zones = ["example.net", "dev.example.net", "example.org"];

  it("splits a saved hostname into its label and the longest zone", () => {
    expect(splitHostname("capy.example.net", zones)).toEqual({ sub: "capy", zone: "example.net" });
    expect(splitHostname("a.dev.example.net", zones)).toEqual({ sub: "a", zone: "dev.example.net" });
    expect(splitHostname("web.capy.example.org", zones)).toEqual({ sub: "web.capy", zone: "example.org" });
  });

  it("falls back to capy in the first zone when the hostname is under none", () => {
    expect(splitHostname("capy.example.com", zones)).toEqual({ sub: "capy", zone: "example.net" });
    expect(splitHostname(null, zones)).toEqual({ sub: "capy", zone: "example.net" });
    expect(splitHostname("example.net", zones)).toEqual({ sub: "capy", zone: "example.net" });
    expect(splitHostname("capy.x", [])).toEqual({ sub: "capy", zone: "" });
  });

  it("joins only valid labels under a zone", () => {
    expect(joinHostname("capy", "example.net")).toBe("capy.example.net");
    expect(joinHostname(" Web.Capy ", "example.org")).toBe("web.capy.example.org");
    expect(joinHostname("", "example.net")).toBe(null);
    expect(joinHostname("-x", "example.net")).toBe(null);
    expect(joinHostname("a b", "example.net")).toBe(null);
    expect(joinHostname("capy", "")).toBe(null);
    expect([validSubdomain("capy"), validSubdomain("a-b"), validSubdomain("a."), validSubdomain("x".repeat(64))]).toEqual([true, true, false, false]);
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

  it("explains a quick tunnel without a hostname of its own", () => {
    expect(tunnelMessage({ state: "needsUpdate" }, {}).link).toBe(INSTALL_CLOUDFLARED);
    expect(tunnelMessage({ state: "unprotected" }, { quick: true }).text).not.toContain("capy.example.com");
    expect(tunnelMessage({ state: "unreachable" }, { quick: true }).text).not.toContain("capy.example.com");
  });

  it("only links to Tailscale's own site", () => {
    expect(tunnelMessage({ state: "needsEnable", url: "https://evil.example.com/" }, {}).link).toBe(null);
  });
});

describe("the tunnel that was saved", () => {
  it("is one that was connected before, of the same kind", () => {
    const named = { tunnel: "capy", hostname: "capy.example.com", quick: false };
    const asNamed = { tunnel: "capy", hostname: named.hostname };
    const asQuick = { isQuick: true, mail: " a@example.com " };
    const quick = { ...named, quick: true, allowedMail: "a@example.com" };
    expect([isSavedTunnel(named, asNamed), isSavedTunnel(quick, asQuick), isSavedTunnel({ allowedMail: "a@example.com" }, { ...asQuick, isOnlyKind: true })]).toEqual([true, true, true]);
    for (const [saved, form] of [
      [null, asNamed], [{}, asNamed], [{ tunnel: "capy" }, asNamed], [named, asQuick], [quick, asNamed], [{ quick: true }, { isQuick: true }], [{ allowedMail: "a@example.com" }, asQuick],
      // The form proposes another domain when the saved one is not in the account any more.
      [named, { ...asNamed, hostname: "capy.other.com" }], [named, { ...asNamed, tunnel: "other" }], [quick, { isQuick: true, mail: "b@example.com" }],
    ]) expect(isSavedTunnel(saved, form)).toBe(false);
  });
});

describe("connecting a phone", () => {
  it("shows the QR when a remote mode is already up", () => {
    for (const mode of ["tailscale", "tailscale-ip", "cloudflare"]) {
      expect(webAccess.phoneStep({ mode, isLive: true, isAvailable: false, isConfigured: false, isPublic: false }), mode).toBe("show");
    }
  });

  it("connects Tailscale when it is available", () => {
    expect(webAccess.phoneStep({ mode: "tailscale", isLive: false, isAvailable: true })).toBe("connect");
    expect(webAccess.phoneStep({ mode: "tailscale-ip", isLive: false, isAvailable: true })).toBe("connect");
  });

  it("connects a configured Cloudflare that is not public", () => {
    expect(webAccess.phoneStep({ mode: "cloudflare", isLive: false, isAvailable: true, isConfigured: true, isPublic: false })).toBe("connect");
  });

  it("asks before a public or unconfigured Cloudflare", () => {
    expect(webAccess.phoneStep({ mode: "cloudflare", isLive: false, isAvailable: true, isConfigured: true, isPublic: true })).toBe("ask");
    expect(webAccess.phoneStep({ mode: "cloudflare", isLive: false, isAvailable: true, isConfigured: false, isPublic: false })).toBe("ask");
  });

  it("asks when the saved mode is not available or there is none", () => {
    expect(webAccess.phoneStep({ mode: "tailscale", isLive: false, isAvailable: false })).toBe("ask");
    expect(webAccess.phoneStep({ mode: "local", isLive: false })).toBe("ask");
  });
});
