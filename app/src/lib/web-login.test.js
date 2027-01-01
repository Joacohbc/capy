import { beforeEach, describe, expect, it } from "vitest";
import { createWebLogin, deviceName } from "@/lib/web-login.js";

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
    for (const reason of ["unreadable", "token", undefined]) {
      login.credential();
      login.refuse(reason);
      expect(login.credential().deviceToken).toBe("own");
    }
    login.refuse("revoked");
    expect(kept.size).toBe(0);
    login.credential();
    expect(login.hadCredential()).toBe(false);
  });

  it("works without storage and without an address", () => {
    const bare = createWebLogin({ storage: () => undefined, userAgent: "" });
    expect(bare.readHash("")).toBe(false);
    expect(bare.credential()).toEqual({ device: { name: "" } });
    bare.welcome({ device: { token: "x" } });
    expect(bare.credential().deviceToken).toBe("x");
    bare.refuse("revoked");
    expect(bare.credential().deviceToken).toBeUndefined();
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
    kept.set("capy-web-device", "old");
    login.credential();
    kept.set("capy-web-device", "new");
    login.refuse("revoked");
    expect(kept.get("capy-web-device")).toBe("new");
  });

  it("names the browser and the system", () => {
    expect(deviceName(ANDROID)).toBe("Chrome · Android");
    expect(deviceName("Mozilla/5.0 (iPhone; CPU iPhone OS 19_0 like Mac OS X) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/19.0 Mobile/15E148 Safari/604.1")).toBe("Safari · iPhone");
    expect(deviceName("Mozilla/5.0 (X11; Linux x86_64; rv:140.0) Gecko/20100101 Firefox/140.0")).toBe("Firefox · Linux");
    expect(deviceName("Mozilla/5.0 (Windows NT 10.0) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/140.0 Safari/537.36 Edg/140.0")).toBe("Edge · Windows");
  });
});
