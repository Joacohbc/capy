// The hot-exit backups of the editors. In a browser the connection can be down when one changes: then
// what each file should have waits here, and is written when capy-web is back, before the page loads again.
import { invoke, isWebMode } from "@/lib/ipc.js";

/** capy-web closes the connection for a message of 16 MiB. */
const MAX_WEB_BYTES = 12 * 1024 * 1024;

/** key → the text of its backup, or null to delete it. What the server already has is not here. */
const wanted = new Map();
/** key → the call of it that is on its way. One at a time, so an old one never lands over a newer. */
const sending = new Map();
/** Of each open editor: writes now what it was going to write in a moment. */
const flushes = new Set();

const isTooBig = (json) => json.length > MAX_WEB_BYTES / 4 && isWebMode() && new Blob([json]).size > MAX_WEB_BYTES;

/** Whether the server has the last one. */
function send(key) {
  if (sending.has(key)) return sending.get(key);
  if (!wanted.has(key)) return Promise.resolve(true);
  const json = wanted.get(key);
  if (json !== null && isTooBig(json)) return Promise.resolve(false);
  const call = (json === null ? invoke("backup_delete", { key }) : invoke("backup_write", { key, json })).then(
    () => true,
    () => false,
  );
  const done = call.then((isSaved) => {
    sending.delete(key);
    if (!isSaved) return false;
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

/** Writes all that waits. False if something is only in this page. */
export async function saveWaiting() {
  for (const flush of flushes) flush();
  const saved = await Promise.all([...wanted.keys()].map(send));
  return saved.every(Boolean);
}
