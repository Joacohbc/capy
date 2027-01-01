// The hot-exit backups of the editors. In a browser the connection can be down when one is written: it
// waits here and is written when capy-web is back, before the page loads again.
import { invoke } from "@/lib/ipc.js";

const waiting = new Map();

export function saveBackup(key, json) {
  waiting.set(key, json);
  return invoke("backup_write", { key, json }).then(
    () => waiting.get(key) === json && waiting.delete(key),
    () => {},
  );
}

export function dropBackup(key) {
  waiting.delete(key);
  return invoke("backup_delete", { key });
}

export const saveWaiting = () => Promise.all([...waiting].map(([key, json]) => saveBackup(key, json)));
