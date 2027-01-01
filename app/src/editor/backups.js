// The hot-exit backups of the editors. In a browser the connection can be down when one changes: then
// what each file should have waits here, and is written when capy-web is back, before the page loads again.
import { invoke, isWebMode } from "@/lib/ipc.js";
import { TransportClosedError } from "@/lib/web-transport.js";

/** capy-web closes the connection for a message of 16 MiB. */
const MAX_WEB_BYTES = 15 * 1024 * 1024;

/** key → the text of its backup, or null to delete it. What the server already has is not here. */
const wanted = new Map();
/** key → the call of it that is on its way. One at a time, so an old one never lands over a newer. */
const sending = new Map();
/** Of each open editor: writes now what it was going to write in a moment. */
const flushes = new Set();

/** The server ignores a change that arrives after a newer one of this page. */
const page = globalThis.crypto?.getRandomValues ? Array.from(crypto.getRandomValues(new Uint32Array(2))).join("-") : String(Math.random());
let number = 0;

/** As it travels: a text inside of a JSON, where each character takes up to 6 bytes. */
const isTooBig = (json) => json.length > MAX_WEB_BYTES / 6 && isWebMode() && new Blob([JSON.stringify(json)]).size > MAX_WEB_BYTES;

/** Whether the server has the last one. */
function send(key) {
  if (sending.has(key)) return sending.get(key);
  if (!wanted.has(key)) return Promise.resolve(true);
  const json = wanted.get(key);
  if (json !== null && isTooBig(json)) return Promise.resolve(false);
  const turn = { page, number: ++number };
  const call = (json === null ? invoke("backup_delete", { key, turn }) : invoke("backup_write", { key, json, turn })).then(
    () => null,
    (error) => error,
  );
  const done = call.then((error) => {
    sending.delete(key);
    // Cut: it waits for the connection. Refused: what came after may be good.
    if (error && (error instanceof TransportClosedError || wanted.get(key) === json)) return false;
    if (wanted.get(key) !== json) return send(key);
    wanted.delete(key);
    return true;
  });
  sending.set(key, done);
  return done;
}

export function saveBackup(key, json) {
  wanted.set(key, json);
  return send(key);
}

export function dropBackup(key) {
  wanted.set(key, null);
  return send(key);
}

export function onFlush(flush) {
  flushes.add(flush);
  return () => flushes.delete(flush);
}

/** Writes all that waits, also what the user writes meanwhile. False if something is only in this page. */
export async function saveWaiting() {
  for (;;) {
    for (const flush of flushes) flush();
    if (!wanted.size) return true;
    const saved = await Promise.all([...wanted.keys()].map(send));
    if (!saved.every(Boolean)) return false;
  }
}
