/**
 * Notices of the agents on this phone (D76): the subscription of the browser to its push service,
 * which capy uses from then on, also with the page closed.
 */
import { invoke } from "@/lib/ipc.js";
import { t } from "@/lib/i18n.js";

/** Why this browser cannot get notices, or null. */
export function pushObstacle(where = globalThis) {
  if (!where.isSecureContext) return t("Hace falta entrar por HTTPS.");
  const { navigator } = where;
  if (!navigator?.serviceWorker || !where.PushManager || !where.Notification) {
    const isApple = /iPhone|iPad|Macintosh/.test(navigator?.userAgent ?? "") && navigator.maxTouchPoints > 1;
    return isApple ? t("En un iPhone o iPad, primero añade capy a la pantalla de inicio y ábrelo desde allí.") : t("Este navegador no permite notificaciones");
  }
  return where.Notification.permission === "denied" ? t("Las notificaciones están bloqueadas: permítelas para esta dirección en los ajustes del navegador.") : null;
}

/** The user gave permission and did not take it away. */
export const canNotify = (where = globalThis) => !pushObstacle(where) && where.Notification.permission === "granted";

let hasAgentNotices = false;

const bytesOf = (key) => Uint8Array.from(atob(key.replaceAll("-", "+").replaceAll("_", "/")), (char) => char.charCodeAt(0));

const isSameKey = (subscription, key) => {
  const used = new Uint8Array(subscription.options?.applicationServerKey ?? []);
  return used.length === key.length && used.every((byte, at) => byte === key[at]);
};

const INSTALL_MS = 5000;

/** `ready` alone would wait for ever for a worker that could not be installed. */
async function managerOf(where) {
  const worker = where.navigator.serviceWorker;
  const notInstalled = () => new Error(t("La app no terminó de instalarse en este navegador: recarga la página."));
  if (!(await worker.getRegistration())) throw notInstalled();
  let timer;
  const isLate = new Promise((_, reject) => (timer = setTimeout(() => reject(notInstalled()), INSTALL_MS)));
  const registration = await Promise.race([worker.ready, isLate]).finally(() => clearTimeout(timer));
  return registration.pushManager;
}

async function subscription(where) {
  const pushManager = await managerOf(where);
  const key = bytesOf(await invoke("web_push_key"));
  const old = await pushManager.getSubscription();
  if (old && isSameKey(old, key)) return old;
  // Of another capy that was at this address.
  await old?.unsubscribe();
  return pushManager.subscribe({ userVisibleOnly: true, applicationServerKey: key });
}

async function tell(where, agents) {
  const { endpoint, keys } = (await subscription(where)).toJSON();
  await invoke("web_push_subscribe", { subscription: { endpoint, p256dh: keys.p256dh, auth: keys.auth, agents } });
  hasAgentNotices = agents;
}

/** One change at a time: a renewal that started before would put back what the user turns off. */
let turn = Promise.resolve();
const inTurn = (change) => {
  const done = turn.then(change);
  turn = done.catch(() => {});
  return done;
};

/** From a click: the browser asks the user for permission. */
export async function enablePush({ agents = false } = {}, where = globalThis) {
  if ((await where.Notification.requestPermission()) !== "granted") throw new Error(t("El navegador no dio permiso para notificaciones"));
  await inTurn(() => tell(where, agents));
}

export const disablePush = (where = globalThis) => inTurn(() => end(where));

async function end(where) {
  await invoke("web_push_subscribe", { subscription: null });
  hasAgentNotices = false;
  const worker = await where.navigator.serviceWorker?.getRegistration();
  await (await worker?.pushManager.getSubscription())?.unsubscribe();
}

/** Whether capy already tells this device that an agent waits, so that the page does not repeat it. */
export const isToldByPush = () => hasAgentNotices;

/** The browser can change its subscription on its own: told again each time the app starts. */
export const renewPush = (where = globalThis) => inTurn(() => renew(where));

async function renew(where) {
  const device = (await invoke("web_devices_list")).find((one) => one.isThis);
  if (!device?.notices) return void (hasAgentNotices = false);
  // The user took the permission away: capy would go on sending to nobody.
  if (!canNotify(where)) return end(where);
  await tell(where, device.agentNotices);
}

/** One that was pressed while the app was still loading. */
let pressed = null;
const isNotice = (event) => event.data?.type === "notice";
const early = (event) => isNotice(event) && (pressed = event.data.id);
globalThis.navigator?.serviceWorker?.addEventListener?.("message", early);

/** `heard` gets the id of the notice that the user pressed, with capy already open. */
export function onNoticePressed(heard, where = globalThis) {
  const worker = where.navigator?.serviceWorker;
  worker?.removeEventListener("message", early);
  if (pressed) heard(pressed);
  pressed = null;
  const listen = (event) => isNotice(event) && heard(event.data.id);
  worker?.addEventListener("message", listen);
  return () => worker?.removeEventListener("message", listen);
}
