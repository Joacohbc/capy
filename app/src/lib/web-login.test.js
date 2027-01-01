import { beforeEach, describe, expect, it } from "vitest";
import { createWebLogin, deviceName } from "@/lib/web-login.js";
import * as webLogin from "@/lib/web-login.js";

const ANDROID = "Mozilla/5.0 (Linux; Android 16; Pixel 9) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0.0.0 Mobile Safari/537.36";
let kept, login;
const storage = { getItem: (key) => kept.get(key) ?? null, setItem: (key, value) => kept.set(key, value), removeItem: (key) => kept.delete(key) };
const device = { name: "Chrome · Android" };

beforeEach(() => {
  kept = new Map();
  login = createWebLogin({ storage: () => storage, userAgent: ANDROID });
});

describe("what a browser enters with", () => {
  it("changes the token of the run for one of its own, and forgets the first", () => {
    expect(login.readHash("#token=run")).toBe(true);
    expect(login.credential()).toEqual({ token: "run", device });
    login.welcome({ device: { id: "1", token: "own" } });
    expect(login.credential()).toEqual({ deviceToken: "own", device });
    expect([...kept.values()]).toEqual(["own"]);
  });

  it("brings its own token with a new address, so it is not linked twice", () => {
    kept.set("capy-web-device", "own");
    login.readHash("#otk=code");
    expect(login.credential()).toEqual({ deviceToken: "own", otk: "code", device });
    login.welcome({ device: { id: "1" } });
    expect(login.credential()).toEqual({ deviceToken: "own", device });
  });

  it("goes on with the token of the run when it could not be linked", () => {
    login.readHash("#otk=code");
    login.credential();
    login.welcome({ token: "run", deviceError: "20" });
    expect(login.credential()).toEqual({ token: "run", device });
  });

  it("forgets what was revoked, not what cannot be checked now", () => {
    kept.set("capy-web-device", "own");
    // The same address may lead to another machine, which does not know it.
    login.setToken("wrong");
    login.credential();
    login.refuse();
    expect(login.credential()).toEqual({ deviceToken: "own", device });
    login.welcome({ device: { id: "2", token: "another" } });
    expect(login.credential().deviceToken).toBe("another");
  });

  it("works without storage and without an address", () => {
    const bare = createWebLogin({ storage: () => undefined, userAgent: "" });
    expect(bare.readHash("")).toBe(false);
    expect(bare.credential()).toEqual({ device: { name: "" } });
    bare.welcome({ device: { token: "x" } });
    expect(bare.credential().deviceToken).toBe("x");
  });

  it("enters while the page lasts when the storage fails", () => {
    const blocked = createWebLogin({ storage: () => { throw new Error("blocked"); }, userAgent: "" });
    expect(blocked.readHash("#token=run")).toBe(true);
    expect(blocked.credential().token).toBe("run");
  });

  it("keeps the token of the run with a server of before, which links nobody", () => {
    kept.set("capy-web-device", "own");
    login.readHash("#token=run");
    login.credential();
    login.welcome({});
    expect(login.credential()).toEqual({ deviceToken: "own", token: "run", device });
  });

  it("does not forget what another tab got meanwhile", () => {
    login.setToken("old");
    login.credential();
    kept.set("capy-web-token", "new");
    login.refuse();
    expect(kept.get("capy-web-token")).toBe("new");
  });

  it("names the browser and the system", () => {
    expect(deviceName(ANDROID)).toBe("Chrome · Android");
    expect(deviceName("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1")).toBe("Safari · iPhone");
    expect(deviceName("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0")).toBe("Firefox · Linux");
    expect(deviceName("Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0")).toBe("Edge · Windows");
  });
});

describe("what the scanner reads", () => {
  const ORIGIN = "https://capy.example.com";

  it("reads a code or a token for this address", () => {
    expect(webLogin.scannedCredential("https://capy.example.com/#otk=abc123", ORIGIN)).toEqual({ otk: "abc123" });
    expect(webLogin.scannedCredential("https://capy.example.com/#token=abc123", ORIGIN)).toEqual({ token: "abc123" });
    expect(webLogin.scannedCredential("HTTPS://CAPY.EXAMPLE.COM/#otk=abc123", ORIGIN)).toEqual({ otk: "abc123" });
  });

  it("reports another host without sending its code", () => {
    expect(webLogin.scannedCredential("https://other.example.com/#otk=abc123", ORIGIN)).toEqual({ other: "other.example.com" });
    expect(webLogin.scannedCredential("http://capy.example.com/#otk=a", ORIGIN)).toEqual({ other: "capy.example.com" });
    expect(webLogin.scannedCredential("https://capy.example.com:8443/#otk=a", ORIGIN)).toEqual({ other: "capy.example.com:8443" });
  });

  it("ignores this address without a credential and anything else", () => {
    expect(webLogin.scannedCredential("https://capy.example.com/", ORIGIN)).toBe(null);
    expect(webLogin.scannedCredential("https://shop.example.org/menu", ORIGIN), "not of capy, so not another capy").toBe(null);
    for (const text of ["WIFI:S:home;;", "", "javascript:alert(1)#otk=a", null]) {
      expect(webLogin.scannedCredential(text, ORIGIN), String(text)).toBe(null);
    }
  });

  it("puts a one-time code in the next credential", () => {
    login.setCode("abc");
    expect(login.credential()).toEqual({ otk: "abc", device });
  });

  it("knows when the code of a QR was refused", () => {
    login.setCode("abc");
    login.credential();
    expect(login.hadCode()).toBe(true);
    // A revoked browser still brings its own token.
    kept.set("capy-web-device", "own");
    kept.set("capy-web-token", "of before");
    login.setCode("abc");
    login.credential();
    expect(login.hadCode()).toBe(true);
    login.setToken("t");
    login.credential();
    expect(login.hadCode()).toBe(false);
  });
});
