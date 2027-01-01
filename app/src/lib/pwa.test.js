import { existsSync, readFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import { runInNewContext } from "node:vm";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { registerWorker } from "@/lib/pwa.js";

const at = (path) => fileURLToPath(new URL(`../../public${path}`, import.meta.url));
const headers = (own) => ({ get: (name) => (own && name === "X-Capy-Web" ? "1" : null) });
const OFFLINE = { status: 200, ok: true, headers: headers(true) };
const SIGN_IN = { status: 200, ok: true, headers: headers(false) };

describe("the service worker", () => {
  let on, kept, network, page;
  beforeEach(() => {
    [on, kept, page] = [{}, new Map(), async () => OFFLINE];
    const cache = { put: async (path, answer) => void kept.set(path, answer) };
    const self = { addEventListener: (name, run) => (on[name] = run), skipWaiting: vi.fn(), clients: { claim: vi.fn() } };
    runInNewContext(readFileSync(at("/sw.js"), "utf8"), { self, fetch: (request, options) => (request === "/offline.html" ? page(options) : network(request)), caches: { open: async () => cache, match: async (path) => kept.get(path) } });
  });

  const install = () => new Promise((done) => on.install({ waitUntil: done }));
  let later;
  /** What a request gets; undefined if the worker leaves it to the browser. */
  function ask(request) {
    let answer;
    later = [];
    on.fetch({ request: { method: "GET", mode: "navigate", destination: "document", url: "/", ...request }, respondWith: (given) => (answer = given), waitUntil: (work) => later.push(work) });
    return answer;
  }

  it("keeps only the page that says that there is no connection", async () => {
    await install();
    network = async () => ({ status: 200, ok: true, headers: headers(true) });
    await ask();
    await ask({ url: "/index.html" });
    await Promise.all(later);
    expect([...kept.keys()]).toEqual(["/offline.html"]);
  });

  it("never keeps in its place the sign-in of what is in front", async () => {
    await install();
    page = async () => SIGN_IN;
    for (const given of [SIGN_IN, { status: 200, ok: true, headers: headers(true) }]) {
      network = async () => given;
      await ask();
      await Promise.all(later);
      expect(kept.get("/offline.html")).toBe(OFFLINE);
    }
    page = async (options) => (expect(options.redirect).toBe("manual"), { status: 0, ok: false, type: "opaqueredirect", headers: headers(false) });
    await expect(install()).rejects.toThrow();
  });

  it("does not touch what is not opening a page", () => {
    for (const other of [{ method: "POST" }, { mode: "no-cors", destination: "script" }, { mode: "cors", destination: "" }, { mode: "navigate", destination: "iframe" }]) expect(ask(other)).toBeUndefined();
  });

  it("shows it without network, or when a proxy has no server behind", async () => {
    await install();
    network = async () => { throw new TypeError("network"); };
    expect(await ask()).toBe(OFFLINE);
    for (const status of [502, 504, 521, 530]) {
      network = async () => ({ status, ok: false });
      expect(await ask(), status).toBe(OFFLINE);
    }
  });

  it("gives back the answers of capy and the redirect of a sign-in as they are", async () => {
    await install();
    for (const given of [SIGN_IN, { status: 404, ok: false }, { status: 403, ok: false }, { status: 503, ok: false }, { status: 0, ok: false, type: "opaqueredirect" }]) {
      network = async () => given;
      expect(await ask()).toBe(given);
    }
  });

  it("fails as the browser does when it has no page", async () => {
    network = async () => { throw new TypeError("network"); };
    await expect(ask()).rejects.toThrow("network");
  });
});

describe("a notice in the service worker", () => {
  let on, shown, pages, openWindow;
  beforeEach(() => {
    [on, shown, pages, openWindow] = [{}, [], [], vi.fn()];
    const self = {
      addEventListener: (name, run) => (on[name] = run), navigator: { language: "es-UY" },
      registration: { showNotification: async (title, options) => void shown.push({ title, ...options }) },
      clients: { matchAll: async () => pages, openWindow },
    };
    runInNewContext(readFileSync(at("/sw.js"), "utf8"), { self });
  });
  const during = (event, more) => new Promise((done) => on[event]({ waitUntil: done, ...more }));

  it("is always shown, also one that cannot be read", async () => {
    await during("push", { data: { json: () => ({ id: "n1", title: "claude", text: "Listo" }) } });
    await during("push", { data: { json: () => { throw new Error("broken"); } } });
    await during("push", { data: null });
    expect(shown.map(({ title, body, tag }) => [title, body, tag])).toEqual([["claude", "Listo", "n1"], ["capy tiene un aviso", "", undefined], ["capy tiene un aviso", "", undefined]]);
  });

  it("takes to capy when it is pressed: the open window, or a new one", async () => {
    const notification = { close: vi.fn(), data: { id: "n 1" } };
    await during("notificationclick", { notification });
    expect(openWindow).toHaveBeenCalledWith("/?notice=n%201");
    const page = { postMessage: vi.fn(), focus: vi.fn() };
    pages = [{ frameType: "nested" }, { ...page, frameType: "top-level" }];
    await during("notificationclick", { notification });
    expect(page.postMessage).toHaveBeenCalledWith({ type: "notice", id: "n 1" });
    expect(page.focus).toHaveBeenCalled();
    expect(openWindow).toHaveBeenCalledTimes(1);
  });
});

describe("the installed app", () => {
  it("has each icon of its manifest, of the size that it says", () => {
    const manifest = JSON.parse(readFileSync(at("/manifest.webmanifest"), "utf8"));
    expect(manifest.icons.map((icon) => icon.purpose)).toContain("maskable");
    for (const icon of manifest.icons) {
      const png = readFileSync(at(icon.src));
      expect(`${png.readUInt32BE(16)}x${png.readUInt32BE(20)}`).toBe(icon.sizes);
    }
    const html = readFileSync(at("/../index.html"), "utf8");
    expect(html).toContain('rel="manifest" href="/manifest.webmanifest" crossorigin="use-credentials"');
    expect(existsSync(at(html.match(/apple-touch-icon" href="([^"]+)"/)[1]))).toBe(true);
  });

  it("registers its worker only where it can, and ignores a refusal", async () => {
    const register = vi.fn(async () => { throw new Error("redirected"); });
    registerWorker({ isSecureContext: false, navigator: { serviceWorker: { register } } });
    registerWorker({ isSecureContext: true, navigator: {} });
    expect(register).not.toHaveBeenCalled();
    await registerWorker({ isSecureContext: true, navigator: { serviceWorker: { register } } });
    expect(register).toHaveBeenCalledWith("/sw.js", { updateViaCache: "none" });
  });
});
