import { Channel as TauriChannel, invoke as tauriInvoke } from "@tauri-apps/api/core";
import { listen as tauriListen } from "@tauri-apps/api/event";
import { createWebTransport, WebChannel, WEB_PROTOCOL_VERSION } from "@/lib/web-transport.js";
import { featuresFromHello, pluginBase, setFeatures, setPluginBase, setUploadUrl } from "@/lib/platform.js";
import { t } from "@/lib/i18n.js";
import { createWebLogin, scannedCredential } from "@/lib/web-login.js";
import { createConnection } from "@/lib/connection.js";
import { openScanner } from "@/lib/qrScan.js";

export function isTauriRuntime() {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function isWebMode() {
  return !isTauriRuntime();
}

let webTransport = null;
let stopScanner = () => {};

function closeGate() {
  stopScanner();
  stopScanner = () => {};
  const gate = globalThis.document?.querySelector(".token-gate");
  if (gate?.parentNode) gate.parentNode.removeChild(gate);
}

let helloSeen = null;
const helloReady = new Promise((resolve) => (helloSeen = resolve));

function onHello(hello) {
  // Before any reload: its token is given only once.
  login.welcome(hello);
  closeGate();
  tellNotLinked(hello.deviceError ?? null);
  const isOther = hello.webProtocolVersion !== WEB_PROTOCOL_VERSION;
  if (!isOther) globalThis.sessionStorage?.removeItem("capy-web-reloaded");
  // A server of another version would answer with other shapes: load its own UI instead, once. And a
  // restarted one serves plugin files under a new key: modules, pets and icons already loaded point at
  // the old one, so start over (layout and unsaved buffers are kept by the server).
  const mustReload = (isOther && !globalThis.sessionStorage?.getItem("capy-web-reloaded")) || (pluginBase() && hello.pluginBase !== pluginBase());
  connection.back();
  const saved = saveWaiting();
  if (mustReload) {
    // What is only in this page would be lost: then it is the user who decides.
    return void saved.then((isSaved) => {
      if (!isSaved) return connection.stale();
      if (isOther) globalThis.sessionStorage?.setItem("capy-web-reloaded", "1");
      globalThis.location?.reload();
    });
  }
  setFeatures(featuresFromHello(hello));
  setPluginBase(hello.pluginBase);
  setUploadUrl(hello.uploadUrl);
  helloSeen(hello);
}

/** What must be saved before the page loads again, or as soon as there is a connection. */
let saveWaiting = async () => true;
export const onConnectionBack = (save) => (saveWaiting = save);

let heardConnection = () => {};
/** `heard` gets how the connection of the page is (`connection.js`); never on the desktop. */
export function onConnection(heard) {
  heardConnection = heard;
  heard(connectionState);
}
let connectionState = null;
const connection = createConnection({ onChange: (state) => heardConnection((connectionState = state)) });

let linkProblem = null;
let heardNotLinked = null;
function tellNotLinked(why) {
  if (why === linkProblem) return;
  linkProblem = why;
  heardNotLinked?.(why);
}
/** `heard` gets why this browser could not be linked, now or later, or null once it is: without it, it will need the URL again. */
export function onNotLinked(heard) {
  heardNotLinked = heard;
  if (linkProblem) heard(linkProblem);
}

const login = createWebLogin({ storage: () => globalThis.localStorage, userAgent: globalThis.navigator?.userAgent });

/** The fragment never reaches the server or its logs, and leaves the address bar. */
function webCredential() {
  if (login.readHash(globalThis.location?.hash)) globalThis.history?.replaceState(null, "", globalThis.location.pathname + globalThis.location.search);
  return login.credential();
}

/**
 * What the page says when capy-web turns it away. Without any token the URL lost its
 * `#token=…` on the way: a Cloudflare login (Access or a quick tunnel's emailed code) returns to
 * the page without the fragment, so opening the full URL again, now signed in, works.
 */
export function deniedText(hadCredential, reason = "token") {
  if (reason === "revoked") return t("Este navegador ya no está vinculado. Para vincularlo otra vez, escanea un QR nuevo de capy.");
  if (reason === "expired") return t("El acceso de este navegador venció. Vincúlalo otra vez con la URL o el QR que muestra capy.");
  if (reason === "unreadable") return t("capy no puede leer la lista de dispositivos vinculados. Revisa Ajustes → Dispositivos vinculados en esa máquina.");
  return hadCredential
    ? t("capy-web rechazó el token: abre la URL con #token=… que imprimió al iniciar.")
    : t("Falta el token: el inicio de sesión de Cloudflare lo quita de la URL. Escanea el QR que muestra capy o pégalo abajo; la sesión de Cloudflare ya quedó iniciada.");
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

/** The one-time code in a pasted link (`…/#otk=…`). Null when there is none. */
export function codeFromInput(text) {
  return String(text ?? "").match(/[#?&]otk=([A-Za-z0-9]{1,128})(?![^&\s#])/)?.[1] ?? null;
}

/**
 * Turned away: says why and offers a field to paste the URL or the token, which is the way in
 * when a sign-in in front of capy-web (Cloudflare) dropped the `#token=…` from the URL. The
 * pasted token is tried on a new WebSocket from this same page, never by reloading it: the
 * reload would go through Cloudflare's sign-in again, while this page's requests already carry
 * its session.
 */
export function onDenied(reason) {
  connection.back();
  const text = reason === "token" && login.hadCode() ? t("Ese código ya se usó o venció. Escanea el QR que capy muestra ahora.") : deniedText(login.hadCredential(), reason);
  login.refuse();
  const doc = globalThis.document;
  if (!doc?.body) return;
  closeGate();
  const el = (tag, cls, text) => Object.assign(doc.createElement(tag), cls ? { className: cls } : {}, text ? { textContent: text } : {});
  const form = el("form", "token-gate");
  const input = Object.assign(el("input"), { type: "password", autocomplete: "off", spellcheck: false, placeholder: reason === "revoked" ? t("Enlace de un solo uso") : t("URL con #token=… o el token") });
  // To a revoked one the token is no use.
  const hint = reason === "revoked" ? t("O pega aquí el enlace de un solo uso que capy muestra con el QR.") : t("O pega aquí la URL completa (o solo el token) que muestra capy en «Abrir esta máquina en un navegador».");
  const error = el("p", "token-gate-error");
  const row = el("div", "token-gate-row");
  row.append(input, Object.assign(el("button", "token-gate-go", t("Entrar")), { type: "submit" }));
  const scanHost = el("div", "token-gate-scan");
  form.append(el("h1", "", t("Abrir capy")), el("p", "", text), el("p", "", hint), row, error, scanHost);
  // It stays until capy-web answers: what is behind cannot be used yet.
  const tryAgain = () => {
    stopScanner();
    error.textContent = t("Conectando…");
    getWebTransport().retry();
  };
  form.addEventListener("submit", (e) => {
    e.preventDefault();
    const code = codeFromInput(input.value);
    const token = tokenFromInput(input.value);
    if (!code && !token) {
      error.textContent = t("No se encontró un token en lo pegado.");
      return;
    }
    if (code) login.setCode(code);
    else login.setToken(token);
    tryAgain();
  });
  // Once the list is corrected, what it has is good again.
  if (!["revoked", "expired"].includes(reason) && login.isLinked()) {
    const again = Object.assign(el("button", "token-gate-go", t("Reintentar")), { type: "button" });
    again.addEventListener("click", tryAgain);
    row.append(again);
  }
  if (globalThis.navigator?.mediaDevices?.getUserMedia) {
    const scan = Object.assign(el("button", "token-gate-scan-btn", t("Escanear QR")), { type: "button" });
    scan.addEventListener("click", () => {
      // Takes the focus from the field, whose keyboard would cover the camera. Safari does not by itself.
      scan.focus();
      stopScanner();
      stopScanner = openScanner({
        into: scanHost,
        onText: (scanned) => {
          const found = scannedCredential(scanned, globalThis.location?.origin);
          if (!found) {
            error.textContent = t("Ese QR no es de capy.");
            return false;
          }
          if (found.other) {
            error.textContent = t("Ese QR es de otra dirección: {host}. Abre esa dirección para entrar.", { host: found.other });
            return false;
          }
          if (found.otk) login.setCode(found.otk);
          else if (found.token) login.setToken(found.token);
          tryAgain();
          return true;
        },
        onClose: () => {
          stopScanner = () => {};
        },
      }).stop;
    });
    row.append(scan);
  }
  doc.body.append(form);
  input.focus();
}

/** A message over the page, with a button; replaces any earlier one. */
export function showNotice(text, button, onClick) {
  const doc = globalThis.document;
  if (!doc?.body) return;
  closeGate();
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
  if (!webTransport) webTransport = createWebTransport({ onHello, onDenied, onUnreachable, onLost: connection.lost, token: webCredential });
  return webTransport;
}

/** Resolves once the transport knows what it offers (at once on the desktop). */
export function transportReady() {
  if (isTauriRuntime()) return Promise.resolve();
  const transport = getWebTransport();
  transport.connect();
  const wake = (isOtherNetwork) => {
    connection.refresh();
    transport.wake(isOtherNetwork);
  };
  globalThis.addEventListener?.("online", () => wake(true));
  globalThis.addEventListener?.("offline", connection.refresh);
  globalThis.addEventListener?.("pagehide", () => transport.rest());
  globalThis.addEventListener?.("pageshow", (event) => event.persisted && wake());
  globalThis.document?.addEventListener("visibilitychange", () => globalThis.document.visibilityState === "visible" && wake());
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
