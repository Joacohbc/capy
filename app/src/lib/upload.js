/**
 * Files handed to an agent from a browser (a pasted image, a dropped or attached file): uploaded
 * to the machine capy-web runs on, where agents read them, and typed into the terminal as paths.
 */

import { uploadUrl } from "@/lib/platform.js";
import { t } from "@/lib/i18n.js";

/** Same cap as `capy_core::paste::MAX_UPLOAD_BYTES`. */
export const MAX_UPLOAD_BYTES = 20 * 1024 * 1024;

const IMAGE_EXT = { "image/png": "png", "image/jpeg": "jpg", "image/webp": "webp", "image/gif": "gif" };

/** Name for a clipboard image, which has none of its own. */
export function pastedImageName(type, now = Date.now()) {
  return `paste-${now}.${IMAGE_EXT[type] ?? "png"}`;
}

/** Files of a paste or drop (`DataTransfer`), in order. */
export function transferFiles(data) {
  return [...(data?.files ?? [])];
}

/** The paths to type: separated by spaces, each quoted if a shell would split or expand it. */
export function pathsLine(paths) {
  return paths.map((p) => (/^[A-Za-z0-9_./-]+$/.test(p) ? p : `'${p.replaceAll("'", "'\\''")}'`)).join(" ");
}

/**
 * Whether the panel menu asked to attach since this terminal last looked: the request counter
 * outlives remounts (switching tabs), and only a rise is a new request.
 */
export function attachAsked(seen, now) {
  return now > seen;
}

/** Uploads one file; resolves to its path on the machine. */
export async function uploadFile(blob, name, url = uploadUrl(), fetcher = globalThis.fetch) {
  if (!url) throw new Error(t("Subir archivos solo está disponible en el navegador"));
  if (blob.size > MAX_UPLOAD_BYTES) throw new Error(t("{name} supera {mb} MB", { name, mb: MAX_UPLOAD_BYTES / (1024 * 1024) }));
  const res = await fetcher(`${url}?name=${encodeURIComponent(name)}`, { method: "POST", body: blob });
  if (!res.ok) throw new Error((await res.text().catch(() => "")) || res.statusText);
  return (await res.json()).path;
}

/** Uploads every file (one at a time, so a cap error names the file) and returns their paths. */
export async function uploadAll(files, upload = uploadFile) {
  const paths = [];
  for (const f of files) paths.push(await upload(f, f.name || pastedImageName(f.type)));
  return paths;
}
