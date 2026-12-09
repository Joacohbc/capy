import { Channel as TauriChannel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { createWebTransport, WebChannel, WEB_PROTOCOL_VERSION } from "@/lib/web-transport.js";
import { featuresFromHello, pluginBase, setFeatures, setPluginBase, setUploadUrl } from "@/lib/platform.js";
import { t } from "@/lib/i18n.js";

export function isTauriRuntime() {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function isWebMode() {
  return !isTauriRuntime();
}

let webTransport = null;

let helloSeen = null;
const helloReady = new Promise((resolve) => (helloSeen = resolve));

function onHello(hello) {
  // A server of another version would answer with other shapes: load its own UI instead.
  if (hello.webProtocolVersion !== WEB_PROTOCOL_VERSION && !globalThis.sessionStorage?.getItem("capy-web-reloaded")) {
    globalThis.sessionStorage?.setItem("capy-web-reloaded", "1");
    return globalThis.location?.reload();
  }
  if (hello.webProtocolVersion === WEB_PROTOCOL_VERSION) globalThis.sessionStorage?.removeItem("capy-web-reloaded");
  // A restarted server serves plugin files under a new key: modules, pets and icons already
  // loaded point at the old one, so start over (layout and unsaved buffers are kept by the server).
  if (pluginBase() && hello.pluginBase !== pluginBase()) return globalThis.location?.reload();
  if (typeof hello.token === "string") globalThis.localStorage?.setItem(TOKEN_KEY, hello.token);
  pendingOtk = null;
  setFeatures(featuresFromHello(hello));
  setPluginBase(hello.pluginBase);
  setUploadUrl(hello.uploadUrl);
  helloSeen(hello);
}

const TOKEN_KEY = "capy-web-token";

/**
 * The token `capy-web` printed (`…/#token=…`). The fragment never reaches the server or its logs;
 * it is kept in this origin's localStorage (which, unlike a cookie, other 127.0.0.1 ports cannot
 * read) and removed from the address bar.
 */
function webToken() {
  const params = new URLSearchParams((globalThis.location?.hash ?? "").replace(/^#/, ""));
  const fromUrl = params.get("token");
  const otk = params.get("otk");
  if (fromUrl) globalThis.localStorage?.setItem(TOKEN_KEY, fromUrl);
  if (otk) pendingOtk = otk;
  if (fromUrl || otk) globalThis.history?.replaceState(null, "", globalThis.location.pathname + globalThis.location.search);
  // A one-time code (the desktop's "Abrir") signs in once; the hello then brings the token.
  if (pendingOtk) return { otk: pendingOtk };
  return globalThis.localStorage?.getItem(TOKEN_KEY) ?? null;
}

let pendingOtk = null;

function onDenied() {
  globalThis.localStorage?.removeItem(TOKEN_KEY);
  const body = globalThis.document?.body;
  if (body) body.textContent = t("capy-web rechazó el token: abre la URL con #token=… que imprimió al iniciar.");
}

function getWebTransport() {
  if (!webTransport) webTransport = createWebTransport({ onHello, onDenied, token: webToken });
  return webTransport;
}

/** Resolves once the transport knows what it offers (at once on the desktop). */
export function transportReady() {
  if (isTauriRuntime()) return Promise.resolve();
  getWebTransport().connect();
  return helloReady;
}

export class Channel {
  constructor() {
    this._inner = isTauriRuntime() ? new TauriChannel() : new WebChannel();
  }

  get onmessage() {
    return this._inner.onmessage;
  }

  set onmessage(fn) {
    this._inner.onmessage = fn;
  }
}

export function unwrapInvokeArgs(args) {
  if (
    !args ||
    typeof args !== "object" ||
    Array.isArray(args) ||
    args instanceof ArrayBuffer ||
    ArrayBuffer.isView(args)
  ) {
    return args;
  }
  const unwrapped = {};
  for (const [k, v] of Object.entries(args)) {
    unwrapped[k] = v instanceof Channel ? v._inner : v;
  }
  return unwrapped;
}

export function invoke(cmd, args, options) {
  const unwrapped = unwrapInvokeArgs(args);
  if (isTauriRuntime()) {
    return tauriInvoke(cmd, unwrapped, options);
  }
  return getWebTransport().invoke(cmd, unwrapped);
}

export function listen(event, handler) {
  if (isTauriRuntime()) return tauriListen(event, handler);
  return getWebTransport().listen(event, handler);
}
