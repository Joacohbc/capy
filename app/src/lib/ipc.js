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
  if (pendingOtk) return (sentCredential = { otk: pendingOtk });
  return (sentCredential = globalThis.localStorage?.getItem(TOKEN_KEY) ?? null);
}

let pendingOtk = null;
let sentCredential = null;

/**
 * What the page says when capy-web turns it away. Without any token the URL lost its
 * `#token=…` on the way: a Cloudflare login (Access or a quick tunnel's emailed code) returns to
 * the page without the fragment, so opening the full URL again, now signed in, works.
 */
export function deniedText(hadCredential) {
  return hadCredential
    ? t("capy-web rechazó el token: abre la URL con #token=… que imprimió al iniciar.")
    : t("Falta el token: el inicio de sesión de Cloudflare lo quita de la URL. Pégalo abajo; la sesión de Cloudflare ya quedó iniciada.");
}

/**
 * The token in what the user pastes: the whole URL (`…/#token=…`, also `?token=`) or the bare
 * token. Null when there is none.
 */
export function tokenFromInput(text) {
  const raw = String(text ?? "").trim();
  const found = raw.match(/[#?&]token=([^&\s#]+)/);
  let token = raw;
  try {
    if (found) token = decodeURIComponent(found[1]);
  } catch {
    return null;
  }
  return token && token.length <= 512 && !/[\s#?&=/]/.test(token) ? token : null;
}

/**
 * Turned away: says why and offers a field to paste the URL or the token, which is the way in
 * when a sign-in in front of capy-web (Cloudflare) dropped the `#token=…` from the URL. The
 * pasted token is tried on a new WebSocket from this same page, never by reloading it: the
 * reload would go through Cloudflare's sign-in again, while this page's requests already carry
 * its session.
 */
function onDenied() {
  globalThis.localStorage?.removeItem(TOKEN_KEY);
  const doc = globalThis.document;
  if (!doc?.body) return;
  doc.querySelector(".token-gate")?.remove();
  const el = (tag, cls, text) => Object.assign(doc.createElement(tag), cls ? { className: cls } : {}, text ? { textContent: text } : {});
  const form = el("form", "token-gate");
  const input = Object.assign(el("input"), { type: "password", autocomplete: "off", spellcheck: false, placeholder: t("URL con #token=… o el token") });
  const error = el("p", "token-gate-error");
  const row = el("div", "token-gate-row");
  row.append(input, Object.assign(el("button", "token-gate-go", t("Entrar")), { type: "submit" }));
  form.append(el("h1", "", t("Abrir capy")), el("p", "", deniedText(!!sentCredential)), el("p", "", t("O pega aquí la URL completa (o solo el token) que muestra capy en «Abrir esta máquina en un navegador».")), row, error);
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    const token = tokenFromInput(input.value);
    if (!token) {
      error.textContent = t("No se encontró un token en lo pegado.");
      return;
    }
    globalThis.localStorage?.setItem(TOKEN_KEY, token);
    form.remove();
    getWebTransport().retry();
  });
  doc.body.append(form);
  input.focus();
}

/** A message over the page, with a button; replaces any earlier one. */
export function showNotice(text, button, onClick) {
  const doc = globalThis.document;
  if (!doc?.body) return;
  doc.querySelector(".token-gate")?.remove();
  const box = Object.assign(doc.createElement("div"), { className: "token-gate" });
  const p = Object.assign(doc.createElement("p"), { textContent: text });
  const go = Object.assign(doc.createElement("button"), { className: "token-gate-go", type: "button", textContent: button });
  go.addEventListener("click", onClick);
  box.append(Object.assign(doc.createElement("h1"), { textContent: t("Abrir capy") }), p, go);
  doc.body.append(box);
}

/** The WebSocket never got through (a proxy's sign-in in front of it, capy-web stopped). */
function onUnreachable() {
  showNotice(t("No se pudo conectar con capy-web. Si entraste por Cloudflare, puede que su sesión no llegue al WebSocket o haya vencido: recarga e inicia sesión otra vez. Si no, revisa que capy-web siga activo."), t("Recargar"), () => globalThis.location?.reload());
}

function getWebTransport() {
  if (!webTransport) webTransport = createWebTransport({ onHello, onDenied, onUnreachable, token: webToken });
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
